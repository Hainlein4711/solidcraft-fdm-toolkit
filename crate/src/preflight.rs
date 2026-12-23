//! Preflight: per-body print checks for the docked panel, pure and testable without the host.
//!
//! For every body the panel shows whether it fits the printer's build volume, how much area
//! overhangs, and how much filament it takes and costs. The printer profile is per user
//! (user storage key `printer`).
//!
//! Orientation: when a body has a print face (`body.print_faces`), the build direction is the
//! opposite of that face's normal; otherwise it is +Z as modelled. The overhang comes from the
//! host's exact `inspect.overhang.report` along that direction. The footprint is checked from the
//! design's bounding box only when the body is printed as modelled (+Z); with another print face
//! only the height is checked, because an axis-aligned box says nothing about the turned footprint.
//!
//! Gaps: with two or more bodies, each gets its nearest other body from the host's exact
//! `inspect.clearance`. Bodies that overlap or touch print as one piece; a gap below the
//! clearance saved with the tolerance calibration (`tolerance-save`) may fuse, which matters for
//! print-in-place parts and for parts placed side by side on the plate.

use crate::i18n::{decimal, t, tf};
use serde_json::{Map, Value, json};

use crate::heat_set::{PlanError, field};

/// The user's printer and filament.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    pub bed_x: f64,
    pub bed_y: f64,
    pub bed_z: f64,
    pub filament_diameter: f64,
    pub density: f64,
    pub price_per_kg: f64,
    /// Share of the solid volume that is printed, in percent (100 = solid).
    pub fill_percent: f64,
}

pub const DEFAULT_PROFILE: Profile = Profile {
    bed_x: 220.0,
    bed_y: 220.0,
    bed_z: 250.0,
    filament_diameter: 1.75,
    density: 1.24,
    price_per_kg: 20.0,
    fill_percent: 100.0,
};

/// Field name, allowed range.
const FIELDS: &[(&str, (f64, f64))] = &[
    ("bed_x", (10.0, 2000.0)),
    ("bed_y", (10.0, 2000.0)),
    ("bed_z", (10.0, 2000.0)),
    ("filament_diameter", (1.0, 3.5)),
    ("density", (0.5, 3.0)),
    ("price_per_kg", (0.0, 1000.0)),
    ("fill_percent", (1.0, 100.0)),
];

/// The panel's check line after a refresh, and after the design changed since.
pub const FRESH: &str = "up to date";
pub const STALE: &str = "design changed: press Refresh";

/// Gaps up to this count as touching, in mm.
const TOUCHING_MM: f64 = 1e-3;

/// Overhang below this counts as none, in mm².
pub const OVERHANG_NONE_MM2: f64 = 1.0;
/// Bodies with more overhang reports than this are left out of the overhang check.
pub const MAX_BODIES: usize = 64;

impl Profile {
    fn get(&self, key: &str) -> f64 {
        match key {
            "bed_x" => self.bed_x,
            "bed_y" => self.bed_y,
            "bed_z" => self.bed_z,
            "filament_diameter" => self.filament_diameter,
            "density" => self.density,
            "price_per_kg" => self.price_per_kg,
            _ => self.fill_percent,
        }
    }

    fn set(&mut self, key: &str, v: f64) {
        match key {
            "bed_x" => self.bed_x = v,
            "bed_y" => self.bed_y = v,
            "bed_z" => self.bed_z = v,
            "filament_diameter" => self.filament_diameter = v,
            "density" => self.density = v,
            "price_per_kg" => self.price_per_kg = v,
            _ => self.fill_percent = v,
        }
    }

    pub fn to_json(self) -> Value {
        let mut m = Map::new();
        for (key, _) in FIELDS {
            m.insert((*key).into(), json!(self.get(key)));
        }
        Value::Object(m)
    }

    /// The stored profile; invalid or missing values fall back to the defaults.
    pub fn from_stored(stored: &Value) -> Profile {
        let mut p = DEFAULT_PROFILE;
        for (key, range) in FIELDS {
            if let Some(v) = stored
                .get(key)
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= range.0 && *v <= range.1)
            {
                p.set(key, v);
            }
        }
        p
    }

    /// The profile after the `printer-profile` entry's parameters; fields left out keep the
    /// stored value.
    pub fn with_params(stored: &Value, params: &Value) -> Result<Profile, PlanError> {
        if !params.is_object() {
            return Err(field("params", "must be an object"));
        }
        let mut p = Profile::from_stored(stored);
        for (key, range) in FIELDS {
            match params.get(key) {
                None | Some(Value::Null) => {}
                Some(v) => {
                    let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
                    if !(n.is_finite() && n >= range.0 && n <= range.1) {
                        return Err(field(
                            key,
                            tf("must be between {0} and {1}", &[&range.0, &range.1]),
                        ));
                    }
                    p.set(key, n);
                }
            }
        }
        Ok(p)
    }

    /// Dialog patches: the stored values as defaults.
    pub fn dialog_patches(&self) -> Value {
        let mut m = Map::new();
        for (key, _) in FIELDS {
            m.insert((*key).into(), json!({ "default": self.get(key) }));
        }
        Value::Object(m)
    }
}

/// A body from `inspect.measure`.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub name: String,
    pub closed: bool,
    pub volume_mm3: f64,
    pub size: [f64; 3],
}

/// The bodies in an `inspect.measure` reply, at most `MAX_BODIES`.
pub fn bodies(measure: &Value) -> Vec<Body> {
    let list = measure
        .get("bodies")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut out = Vec::new();
    for b in list.iter().take(MAX_BODIES) {
        let Some(name) = b.get("name").and_then(Value::as_str) else {
            continue;
        };
        let corner = |k: &str| -> Option<[f64; 3]> {
            let a = b.get("bbox")?.get(k)?.as_array()?;
            if a.len() != 3 {
                return None;
            }
            let mut v = [0.0; 3];
            for (o, c) in v.iter_mut().zip(a) {
                *o = c.as_f64().filter(|x| x.is_finite())?;
            }
            Some(v)
        };
        let size = match (corner("min"), corner("max")) {
            (Some(lo), Some(hi)) => [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]],
            _ => [0.0; 3],
        };
        out.push(Body {
            name: name.to_string(),
            closed: b.get("closed").and_then(Value::as_bool).unwrap_or(false),
            volume_mm3: b
                .get("volume_mm3")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0),
            size,
        });
    }
    out
}

/// The print face name per body from a `body.print_faces` reply.
pub fn print_face(print_faces: &Value, body: &str) -> Option<String> {
    print_faces
        .get("bodies")?
        .as_array()?
        .iter()
        .find(|b| b.get("body").and_then(Value::as_str) == Some(body))?
        .get("face")?
        .as_str()
        .map(str::to_string)
}

/// The build direction for a print face, from a `model.faces` reply: the face's normal reversed.
pub fn up_from_faces(faces: &Value, face: &str) -> Option<[f64; 3]> {
    let f = faces
        .get("faces")?
        .as_array()?
        .iter()
        .find(|f| f.get("name").and_then(Value::as_str) == Some(face))?;
    let n = f.get("plane_normal")?.as_array()?;
    if n.len() != 3 {
        return None;
    }
    let mut up = [0.0; 3];
    for (o, c) in up.iter_mut().zip(n) {
        *o = -c.as_f64().filter(|x| x.is_finite())?;
    }
    let len = (up[0] * up[0] + up[1] * up[1] + up[2] * up[2]).sqrt();
    (len > 1e-9).then(|| [up[0] / len, up[1] / len, up[2] / len])
}

/// Whether `up` is +Z, so the body prints as modelled.
pub fn is_plus_z(up: [f64; 3]) -> bool {
    up[2] > 1.0 - 1e-9
}

/// What the host measured for one body along its build direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Overhang {
    pub area_mm2: f64,
    /// Height along the build direction, when known from the reports.
    pub height_mm: Option<f64>,
}

/// Reads the overhang report along `up` and, for a turned body, the report against it.
pub fn overhang(along: &Value, against: Option<&Value>) -> Option<Overhang> {
    let area = along
        .get("total_area_mm2")
        .and_then(Value::as_f64)
        .filter(|a| a.is_finite())?
        .max(0.0);
    let height = against.and_then(|a| {
        let plate = along.get("plate_level_mm")?.as_f64()?;
        let top = -a.get("plate_level_mm")?.as_f64()?;
        (plate.is_finite() && top.is_finite()).then(|| (top - plate).max(0.0))
    });
    Some(Overhang {
        area_mm2: area,
        height_mm: height,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    Fits,
    /// Fits when turned 90° about Z on the bed.
    TurnOnBed,
    TooBig,
    /// Turned body: the height fits; the footprint is not checked.
    HeightFits,
    TooTall,
}

impl Fit {
    pub fn label(self) -> &'static str {
        match self {
            Fit::Fits => "fits",
            Fit::TurnOnBed => "fits turned 90° on the bed",
            Fit::TooBig => "too big",
            Fit::HeightFits => "height fits",
            Fit::TooTall => "too tall",
        }
    }
}

/// One table row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub body: String,
    pub status: &'static str,
    pub orientation: String,
    pub size: String,
    pub fit: Fit,
    /// `None`: not measured.
    pub overhang_mm2: Option<f64>,
    pub volume_cm3: f64,
    pub filament_g: f64,
    pub filament_m: f64,
    pub cost: f64,
    /// The nearest other body; `None` with one body or when not measured.
    pub gap: Option<Gap>,
}

/// A body's nearest other body.
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    pub other: String,
    pub distance_mm: f64,
    pub overlap: bool,
}

/// Each body's nearest other body from an `inspect.clearance` reply (asked with `nearest: 1`):
/// an overlap first (the largest), else the nearest neighbour.
pub fn gaps(reply: &Value) -> Vec<(String, Gap)> {
    let mut out: Vec<(String, Gap, f64)> = Vec::new();
    for o in reply
        .get("overlaps")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let (Some(a), Some(b)) = (
            o.get("a").and_then(Value::as_str),
            o.get("b").and_then(Value::as_str),
        ) else {
            continue;
        };
        let v = o.get("volume_mm3").and_then(Value::as_f64).unwrap_or(0.0);
        for (me, other) in [(a, b), (b, a)] {
            let gap = Gap {
                other: other.to_string(),
                distance_mm: 0.0,
                overlap: true,
            };
            match out.iter_mut().find(|(n, _, _)| n == me) {
                Some(e) if v > e.2 => *e = (me.to_string(), gap, v),
                Some(_) => {}
                None => out.push((me.to_string(), gap, v)),
            }
        }
    }
    if let Some(nearest) = reply.get("nearest").and_then(Value::as_object) {
        for (me, list) in nearest {
            if out.iter().any(|(n, _, _)| n == me) {
                continue;
            }
            let first = list.as_array().and_then(|l| l.first());
            let (Some(other), Some(d)) = (
                first.and_then(|f| f.get("body")).and_then(Value::as_str),
                first
                    .and_then(|f| f.get("distance_mm"))
                    .and_then(Value::as_f64)
                    .filter(|d| d.is_finite() && *d >= 0.0),
            ) else {
                continue;
            };
            out.push((
                me.clone(),
                Gap {
                    other: other.to_string(),
                    distance_mm: d,
                    overlap: false,
                },
                0.0,
            ));
        }
    }
    out.into_iter().map(|(n, g, _)| (n, g)).collect()
}

/// Puts a body's gap into its row. `clearance` is the saved clearance in mm, if any: without
/// one only overlapping and touching bodies are flagged. A gap problem outranks overhang but
/// not a body that is too big or not closed.
pub fn add_gap(row: &mut Row, gap: Gap, clearance: Option<f64>) {
    let status = if gap.overlap {
        Some("Overlaps another body")
    } else if gap.distance_mm <= TOUCHING_MM {
        Some("Touches another body")
    } else if clearance.is_some_and(|c| gap.distance_mm < c) {
        Some("Gap below clearance")
    } else {
        None
    };
    if let Some(s) = status
        && matches!(row.status, "OK" | "Needs supports")
    {
        row.status = s;
    }
    row.gap = Some(Gap {
        distance_mm: round(gap.distance_mm, 3),
        ..gap
    });
}

/// The gap as the panel shows it.
fn gap_text(gap: &Gap) -> String {
    if gap.overlap {
        tf("overlaps {0}", &[&gap.other])
    } else {
        tf("{0} to {1}", &[&decimal(gap.distance_mm, 2), &gap.other])
    }
}

fn round(v: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (v * f).round() / f
}

/// Builds a body's row. `print_face` names its print face, if any; `up` is the build direction.
pub fn row(
    body: &Body,
    print_face: Option<&str>,
    up: [f64; 3],
    overhang: Option<Overhang>,
    p: &Profile,
) -> Row {
    let [x, y, z] = body.size;
    let fit = if is_plus_z(up) {
        if x <= p.bed_x && y <= p.bed_y && z <= p.bed_z {
            Fit::Fits
        } else if y <= p.bed_x && x <= p.bed_y && z <= p.bed_z {
            Fit::TurnOnBed
        } else {
            Fit::TooBig
        }
    } else {
        match overhang.and_then(|o| o.height_mm) {
            Some(h) if h <= p.bed_z => Fit::HeightFits,
            Some(_) => Fit::TooTall,
            None => Fit::HeightFits,
        }
    };
    let printed_mm3 = body.volume_mm3 * p.fill_percent / 100.0;
    let filament_g = printed_mm3 / 1000.0 * p.density;
    let radius = p.filament_diameter / 2.0;
    let filament_m = printed_mm3 / (std::f64::consts::PI * radius * radius) / 1000.0;
    let overhang_mm2 = overhang.map(|o| o.area_mm2);
    let status = if matches!(fit, Fit::TooBig | Fit::TooTall) {
        "Too big"
    } else if !body.closed {
        "Not closed"
    } else if overhang_mm2.is_some_and(|a| a >= OVERHANG_NONE_MM2) {
        "Needs supports"
    } else {
        "OK"
    };
    Row {
        body: body.name.clone(),
        status,
        orientation: match print_face {
            Some(f) => format!("print face {f}"),
            None => "as modelled (+Z)".into(),
        },
        size: if is_plus_z(up) {
            format!("{} × {} × {}", fixed(x), fixed(y), fixed(z))
        } else {
            match overhang.and_then(|o| o.height_mm) {
                Some(h) => tf("height {0}", &[&fixed(h)]),
                None => "–".into(),
            }
        },
        fit,
        overhang_mm2: overhang_mm2.map(|a| round(a, 1)),
        volume_cm3: round(body.volume_mm3 / 1000.0, 2),
        filament_g: round(filament_g, 1),
        filament_m: round(filament_m, 2),
        cost: round(filament_g / 1000.0 * p.price_per_kg, 2),
        gap: None,
    }
}

/// One decimal, in the current language.
fn fixed(n: f64) -> String {
    format!("{n:.1}").replace('.', &crate::i18n::current().decimal().to_string())
}

/// The orientation as the panel shows it, in the current language. The row keeps the English
/// text, which the reply gives to scripts.
fn orientation(english: &str) -> String {
    match english.strip_prefix("print face ") {
        Some(face) => tf("print face {0}", &[&face]),
        None => t(english),
    }
}

/// A panel cell value, mapped to the host's `value` in the component.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Number(f64),
}

/// The panel data: one table row per body plus a total row, and the profile summary.
pub fn panel_data(rows: &[Row], p: &Profile, clearance: Option<f64>) -> Vec<(String, Cell)> {
    let mut out = Vec::new();
    let text = |s: &str| Cell::Text(s.to_string());
    for (i, r) in rows.iter().enumerate() {
        let base = format!("/bodies/{i}");
        out.push((format!("{base}/id"), Cell::Text(row_id(&r.body))));
        out.push((format!("{base}/body"), text(&r.body)));
        out.push((format!("{base}/status"), text(&t(r.status))));
        out.push((format!("{base}/fix"), text(&t(suggested_fix(r).label()))));
        out.push((
            format!("{base}/orientation"),
            text(&orientation(&r.orientation)),
        ));
        out.push((format!("{base}/size"), text(&r.size)));
        out.push((format!("{base}/fit"), text(&t(r.fit.label()))));
        out.push((
            format!("{base}/overhang"),
            match r.overhang_mm2 {
                Some(a) => Cell::Number(a),
                None => text("–"),
            },
        ));
        out.push((
            format!("{base}/gap"),
            text(&r.gap.as_ref().map(gap_text).unwrap_or_else(|| "–".into())),
        ));
        out.push((format!("{base}/volume"), Cell::Number(r.volume_cm3)));
        out.push((format!("{base}/filament_g"), Cell::Number(r.filament_g)));
        out.push((format!("{base}/filament_m"), Cell::Number(r.filament_m)));
        out.push((format!("{base}/cost"), Cell::Number(r.cost)));
    }
    if rows.len() > 1 {
        let i = rows.len();
        let base = format!("/bodies/{i}");
        let sum = |f: fn(&Row) -> f64| rows.iter().map(f).sum::<f64>();
        let worst = rows
            .iter()
            .map(|r| r.status)
            .find(|s| *s == "Too big")
            .or_else(|| rows.iter().map(|r| r.status).find(|s| *s != "OK"))
            .unwrap_or("OK");
        out.push((format!("{base}/id"), text("total")));
        out.push((format!("{base}/body"), text(&t("Total"))));
        out.push((format!("{base}/status"), text(&t(worst))));
        out.push((
            format!("{base}/volume"),
            Cell::Number(round(sum(|r| r.volume_cm3), 2)),
        ));
        out.push((
            format!("{base}/filament_g"),
            Cell::Number(round(sum(|r| r.filament_g), 1)),
        ));
        out.push((
            format!("{base}/filament_m"),
            Cell::Number(round(sum(|r| r.filament_m), 2)),
        ));
        out.push((
            format!("{base}/cost"),
            Cell::Number(round(sum(|r| r.cost), 2)),
        ));
    }
    out.push(("/profile/state".into(), Cell::Text(t(FRESH))));
    out.push((
        "/profile/clearance".into(),
        Cell::Text(match clearance {
            Some(c) => tf("{0} mm (from the tolerance calibration)", &[&decimal(c, 2)]),
            None => t("none saved: only overlapping and touching bodies are flagged"),
        }),
    ));
    out.push((
        "/profile/printer".into(),
        Cell::Text(format!(
            "{:.0} × {:.0} × {:.0} mm",
            p.bed_x, p.bed_y, p.bed_z
        )),
    ));
    out.push((
        "/profile/filament".into(),
        Cell::Text(tf(
            "{0} mm, {1} g/cm³, {2} % fill, {3} per kg",
            &[
                &decimal(p.filament_diameter, 3),
                &decimal(p.density, 3),
                &decimal(p.fill_percent, 3),
                &decimal(p.price_per_kg, 2),
            ],
        )),
    ));
    out
}

/// What the panel's **Fix selected** button does for a body, from its row's status.
///
/// Only fixes that cannot spoil a design run on their own: a body that is too big is split, a
/// body that needs supports is first turned onto its best face and, once it has a print face,
/// gets its rounds that face down turned into chamfers. Gaps and overlaps are left to the user:
/// moving bodies apart would break a print-in-place part, and an open body needs modelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    Orient,
    PrintableEdges,
    Split,
    None,
}

impl Fix {
    /// The machine-readable name in the reply.
    pub fn code(self) -> &'static str {
        match self {
            Fix::Orient => "orient",
            Fix::PrintableEdges => "printable-edges",
            Fix::Split => "split",
            Fix::None => "none",
        }
    }

    /// The text in the panel's "Suggested fix" column, in English (translated with `t`).
    pub fn label(self) -> &'static str {
        match self {
            Fix::Orient => "Find best orientation",
            Fix::PrintableEdges => "Chamfer rounds facing down",
            Fix::Split => "Split for printer",
            Fix::None => "–",
        }
    }
}

pub fn suggested_fix(row: &Row) -> Fix {
    match row.status {
        "Too big" => Fix::Split,
        "Needs supports" if row.orientation.starts_with("print face ") => Fix::PrintableEdges,
        "Needs supports" => Fix::Orient,
        _ => Fix::None,
    }
}

/// Table row ids carry the body name, so a pick still names the right body after the design
/// changed. The total row is `total`.
const ROW_PREFIX: &str = "b:";

fn row_id(body: &str) -> String {
    format!("{ROW_PREFIX}{body}")
}

/// The body a table row id names; `None` for the total row or an id that is not a body's.
pub fn body_from_row(id: &str) -> Option<&str> {
    id.strip_prefix(ROW_PREFIX).filter(|b| !b.is_empty())
}

/// The body to fix: `body` from a script or agent, else the row picked in the panel, which a
/// panel button sends as `row`.
pub fn fix_target(params: &Value) -> Result<String, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    if let Some(body) = params.get("body").filter(|b| !b.is_null()) {
        return match body.as_str().map(str::trim) {
            Some(b) if !b.is_empty() => Ok(b.to_string()),
            _ => Err(field("body", "must be a body name")),
        };
    }
    params
        .get("row")
        .and_then(Value::as_str)
        .and_then(body_from_row)
        .map(str::to_string)
        .ok_or_else(|| field("row", "pick a body in the Preflight table first"))
}

/// Whether an entry's parameters are a panel event (a click or a table pick) rather than the
/// `design.changed` listener's parameters.
pub fn is_ui_event(params: &Value) -> bool {
    params.get("panel").is_some_and(Value::is_string)
}

/// The panel data after the design changed: only the check line, marked outdated.
pub fn stale_data() -> Vec<(String, Cell)> {
    vec![("/profile/state".into(), Cell::Text(t(STALE)))]
}

/// The most fuel the listener may need to recognise a design and show its stored table: under the
/// host's limit of 1,000,000 for a listener. A design that needs more stays marked as outdated
/// after a fix.
const FUEL_BUDGET: usize = 850_000;
/// Measured with SolidCraft's own fuel count: the call itself, then per byte of the design's
/// `document.inspect` reply and of the stored table.
const FUEL_BASE: usize = 50_000;
const FUEL_PER_DESIGN_BYTE: usize = 50;
const FUEL_PER_TABLE_BYTE: usize = 100;
/// Between the fields of a stored table, and between a cell's path, kind and value.
const FIELD: char = '\u{1e}';
const PART: char = '\u{1f}';

/// The table a fix showed, with the marks of the design it was measured on. The whole table is
/// kept, not only "still up to date": the panel may show other numbers by the time an undo or
/// redo brings that design back.
#[derive(Debug, Clone, PartialEq)]
pub struct Fixed {
    pub design: String,
    pub shape: String,
    pub cells: Vec<(String, Cell)>,
}

impl Fixed {
    /// As JSON text for user storage: one string, since reading a list of cells as JSON costs the
    /// listener several times the fuel. `None` when it is too large for the listener or a name
    /// holds a separator. `design_bytes` is the length of the `document.inspect` reply.
    pub fn to_stored(&self, design_bytes: usize) -> Option<String> {
        let mut text = format!("{}{FIELD}{}", self.design, self.shape);
        for (path, cell) in &self.cells {
            let (kind, value) = match cell {
                Cell::Text(t) => ('t', t.clone()),
                Cell::Number(n) => ('n', n.to_string()),
            };
            if value.contains([FIELD, PART]) {
                return None;
            }
            text.push_str(&format!("{FIELD}{path}{PART}{kind}{PART}{value}"));
        }
        let fuel =
            FUEL_BASE + design_bytes * FUEL_PER_DESIGN_BYTE + text.len() * FUEL_PER_TABLE_BYTE;
        (fuel <= FUEL_BUDGET).then(|| Value::String(text).to_string())
    }

    /// The stored cells, when `still` says that both marks, design and shape, still hold. The
    /// cells are read only then.
    pub fn cells_if<E>(
        stored: &str,
        still: impl FnOnce(&str, &str) -> Result<bool, E>,
    ) -> Result<Option<Vec<(String, Cell)>>, E> {
        let Ok(text) = serde_json::from_str::<String>(stored) else {
            return Ok(None);
        };
        let mut fields = text.split(FIELD);
        let (Some(design), Some(shape)) = (fields.next(), fields.next()) else {
            return Ok(None);
        };
        if !still(design, shape)? {
            return Ok(None);
        }
        Ok(fields
            .map(|f| {
                let mut parts = f.split(PART);
                let (path, kind, value) = (parts.next()?, parts.next()?, parts.next()?);
                let cell = match kind {
                    "t" => Cell::Text(value.to_string()),
                    _ => Cell::Number(value.parse().ok()?),
                };
                Some((path.to_string(), cell))
            })
            .collect())
    }
}

/// The largest `document.inspect` reply the listener reads: it may have grown since the fix.
const MAX_DESIGN_BYTES: usize = 12 * 1024;

/// What a `document.inspect` reply says about the design itself: its parameters, its features and
/// the history marker, as they stand in the reply. The undo count, the unsaved flag, the selection
/// and the revision are left out, since they differ between a run and the listener's call after
/// it. `None` when the reply is too large to read or lacks one of them.
///
/// Scans the text once instead of parsing it, which would cost about ten times the fuel.
pub fn authored(inspect: &str) -> Option<[&str; 3]> {
    if inspect.len() > MAX_DESIGN_BYTES {
        return None;
    }
    let bytes = inspect.as_bytes();
    let (mut depth, mut in_string, mut escaped) = (0u32, false, false);
    // Where the top-level key or value being read starts, and the last key.
    let (mut start, mut key) = (0, "");
    let (mut params, mut timeline, mut marker) = (None, None, None);
    for (i, b) in bytes.iter().enumerate() {
        if in_string {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth += 1;
                if depth == 1 {
                    start = i + 1;
                }
            }
            b':' if depth == 1 => {
                key = inspect.get(start..i)?.trim();
                start = i + 1;
            }
            b',' | b'}' | b']' => {
                if depth == 1 {
                    let value = inspect.get(start..i)?;
                    match key {
                        "\"params\"" => params = Some(value),
                        "\"timeline\"" => timeline = Some(value),
                        "\"marker\"" => marker = Some(value),
                        _ => {}
                    }
                    start = i + 1;
                }
                if *b != b',' {
                    depth = depth.checked_sub(1)?;
                }
            }
            _ => {}
        }
    }
    Some([params?, timeline?, marker?])
}

/// One mark for several texts: equal texts give equal marks. Reads eight bytes at a time, so a
/// long reply costs the listener little fuel. Not cryptographic.
pub fn mark(parts: &[&str]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |w: u64| {
        h = (h ^ w).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        h ^= h >> 32;
    };
    for part in parts {
        add(part.len() as u64);
        for chunk in part.as_bytes().chunks(8) {
            let mut word = [0; 8];
            for (w, b) in word.iter_mut().zip(chunk) {
                *w = *b;
            }
            add(u64::from_le_bytes(word));
        }
    }
    format!("{h:016x}")
}

/// The reply of a refresh: the rows as JSON, for scripts and tests.
pub fn reply(rows: &[Row]) -> Value {
    json!({ "bodies": rows.iter().map(|r| json!({
        "body": r.body,
        "status": r.status,
        "fix": suggested_fix(r).code(),
        "orientation": r.orientation,
        "fit": r.fit.label(),
        "overhang_mm2": r.overhang_mm2,
        "volume_cm3": r.volume_cm3,
        "filament_g": r.filament_g,
        "filament_m": r.filament_m,
        "cost": r.cost,
        "gap": r.gap.as_ref().map(|g| json!({
            "body": g.other,
            "distance_mm": g.distance_mm,
            "overlap": g.overlap,
        })),
    })).collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(size: [f64; 3], volume: f64) -> Body {
        Body {
            name: "B".into(),
            closed: true,
            volume_mm3: volume,
            size,
        }
    }

    #[test]
    fn profile_defaults_stored_and_params() {
        assert_eq!(Profile::from_stored(&json!(null)), DEFAULT_PROFILE);
        let stored = json!({"bed_x": 256, "bed_z": -4, "density": "x"});
        let p = Profile::from_stored(&stored);
        assert_eq!((p.bed_x, p.bed_z, p.density), (256.0, 250.0, 1.24));
        let p =
            Profile::with_params(&stored, &json!({"bed_y": 300, "fill_percent": 40})).expect("ok");
        assert_eq!((p.bed_x, p.bed_y, p.fill_percent), (256.0, 300.0, 40.0));
        assert!(Profile::with_params(&stored, &json!({"bed_y": 5})).is_err());
        assert!(Profile::with_params(&stored, &json!({"density": "heavy"})).is_err());
        assert!(Profile::with_params(&stored, &json!([])).is_err());
        assert_eq!(p.dialog_patches()["bed_x"]["default"], 256.0);
        assert_eq!(Profile::from_stored(&p.to_json()), p);
    }

    #[test]
    fn bodies_and_print_faces_are_read() {
        let m = json!({"bodies": [
            {"name": "Tee", "closed": true, "volume_mm3": 14000.0, "bbox": {"min": [0, 0, 0], "max": [40, 20, 40]}},
            {"closed": true},
            {"name": "Open", "bbox": {"min": [0, 0], "max": [1, 1, 1]}}
        ]});
        let b = bodies(&m);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].size, [40.0, 20.0, 40.0]);
        assert!(!b[1].closed);
        assert_eq!(b[1].size, [0.0; 3]);
        let pf = json!({"bodies": [{"body": "Tee", "face": "F2:+z", "status": "set"}, {"body": "X", "status": "none"}]});
        assert_eq!(print_face(&pf, "Tee").as_deref(), Some("F2:+z"));
        assert_eq!(print_face(&pf, "X"), None);
        let faces = json!({"faces": [{"name": "F2:+z", "plane_normal": [0.0, 0.0, 1.0]}]});
        assert_eq!(up_from_faces(&faces, "F2:+z"), Some([-0.0, -0.0, -1.0]));
        assert_eq!(up_from_faces(&faces, "F9"), None);
    }

    #[test]
    fn fit_and_filament_follow_the_profile() {
        let p = DEFAULT_PROFILE;
        let up = [0.0, 0.0, 1.0];
        let r = row(
            &body([40.0, 20.0, 40.0], 14000.0),
            None,
            up,
            Some(Overhang {
                area_mm2: 600.0,
                height_mm: None,
            }),
            &p,
        );
        assert_eq!(r.fit, Fit::Fits);
        assert_eq!(r.status, "Needs supports");
        assert_eq!(r.volume_cm3, 14.0);
        // 14 cm³ × 1.24 g/cm³ = 17.36 g; 14000 mm³ / (π · 0.875²) = 5820.4 mm = 5.82 m.
        assert_eq!(r.filament_g, 17.4);
        assert_eq!(r.filament_m, 5.82);
        assert_eq!(r.cost, 0.35);
        let wide = row(
            &body([230.0, 200.0, 10.0], 1.0),
            None,
            up,
            None,
            &Profile { bed_x: 240.0, ..p },
        );
        assert_eq!(wide.fit, Fit::Fits);
        let big = row(&body([230.0, 200.0, 10.0], 1.0), None, up, None, &p);
        assert_eq!((big.fit, big.status), (Fit::TooBig, "Too big"));
        let narrow = Profile {
            bed_x: 160.0,
            bed_y: 240.0,
            ..p
        };
        assert_eq!(
            row(&body([230.0, 150.0, 10.0], 1.0), None, up, None, &narrow).fit,
            Fit::TurnOnBed
        );
        let flipped = row(
            &body([40.0, 20.0, 40.0], 14000.0),
            Some("F2:+z"),
            [0.0, 0.0, -1.0],
            Some(Overhang {
                area_mm2: 0.0,
                height_mm: Some(40.0),
            }),
            &p,
        );
        assert_eq!((flipped.fit, flipped.status), (Fit::HeightFits, "OK"));
        assert_eq!(flipped.size, "height 40.0");
        let tall = row(
            &body([1.0, 1.0, 1.0], 1.0),
            Some("F1"),
            [1.0, 0.0, 0.0],
            Some(Overhang {
                area_mm2: 0.0,
                height_mm: Some(300.0),
            }),
            &p,
        );
        assert_eq!((tall.fit, tall.status), (Fit::TooTall, "Too big"));
        let mut open = body([1.0, 1.0, 1.0], 1.0);
        open.closed = false;
        assert_eq!(row(&open, None, up, None, &p).status, "Not closed");
        let half = row(
            &body([1.0, 1.0, 1.0], 14000.0),
            None,
            up,
            None,
            &Profile {
                fill_percent: 50.0,
                ..p
            },
        );
        assert_eq!(half.filament_g, 8.7);
    }

    #[test]
    fn overhang_reads_area_and_height() {
        let along = json!({"total_area_mm2": -0.0, "plate_level_mm": -40.0});
        let against = json!({"plate_level_mm": 0.0});
        assert_eq!(
            overhang(&along, Some(&against)),
            Some(Overhang {
                area_mm2: 0.0,
                height_mm: Some(40.0)
            })
        );
        assert_eq!(overhang(&along, None).and_then(|o| o.height_mm), None);
        assert_eq!(overhang(&json!({}), None), None);
    }

    #[test]
    fn panel_data_has_rows_total_and_profile() {
        let p = DEFAULT_PROFILE;
        let up = [0.0, 0.0, 1.0];
        let a = row(
            &body([1.0, 1.0, 1.0], 1000.0),
            None,
            up,
            Some(Overhang {
                area_mm2: 0.0,
                height_mm: None,
            }),
            &p,
        );
        let mut b = row(&body([1.0, 1.0, 1.0], 2000.0), None, up, None, &p);
        b.body = "C".into();
        let data = panel_data(&[a.clone(), b], &p, None);
        let get = |path: &str| data.iter().find(|(k, _)| k == path).map(|(_, v)| v.clone());
        assert_eq!(get("/bodies/0/status"), Some(Cell::Text("OK".into())));
        assert_eq!(get("/bodies/1/overhang"), Some(Cell::Text("–".into())));
        assert_eq!(get("/bodies/2/body"), Some(Cell::Text("Total".into())));
        assert_eq!(get("/bodies/2/volume"), Some(Cell::Number(3.0)));
        assert_eq!(
            get("/profile/printer"),
            Some(Cell::Text("220 × 220 × 250 mm".into()))
        );
        assert!(
            panel_data(std::slice::from_ref(&a), &p, Some(0.3))
                .iter()
                .all(|(k, _)| !k.starts_with("/bodies/1/"))
        );
        assert_eq!(reply(std::slice::from_ref(&a))["bodies"][0]["fit"], "fits");
        assert_eq!(reply(&[a])["bodies"][0]["fix"], "none");
    }

    #[test]
    fn gaps_from_clearance() {
        let reply = json!({
            "overlaps": [
                {"a": "C", "b": "D", "volume_mm3": 125.0},
                {"a": "D", "b": "E", "volume_mm3": 5.0},
                {"a": 3, "b": "E"}
            ],
            "nearest": {
                "A": [{"body": "B", "distance_mm": 0.2}],
                "B": [{"body": "A", "distance_mm": 0.2}],
                "C": [{"body": "D", "distance_mm": 0.0}],
                "F": [{"body": "G", "distance_mm": 0.0004}],
                "H": [],
                "I": [{"body": "A", "distance_mm": -1}]
            }
        });
        let g = gaps(&reply);
        let get = |n: &str| g.iter().find(|(b, _)| b == n).map(|(_, g)| g.clone());
        assert_eq!(
            get("D").map(|g| (g.other, g.overlap)),
            Some(("C".into(), true))
        );
        assert_eq!(
            get("E").map(|g| (g.other, g.overlap)),
            Some(("D".into(), true))
        );
        assert_eq!(get("C").map(|g| g.overlap), Some(true));
        assert_eq!(
            get("A").map(|g| (g.other, g.distance_mm)),
            Some(("B".into(), 0.2))
        );
        assert_eq!((get("H"), get("I")), (None, None));

        let p = DEFAULT_PROFILE;
        let up = [0.0, 0.0, 1.0];
        let base = row(&body([1.0, 1.0, 1.0], 1000.0), None, up, None, &p);
        let with = |name: &str, clearance: Option<f64>| {
            let mut r = base.clone();
            if let Some(gap) = get(name) {
                add_gap(&mut r, gap, clearance);
            }
            r
        };
        assert_eq!(with("A", None).status, "OK");
        assert_eq!(with("A", Some(0.3)).status, "Gap below clearance");
        assert_eq!(with("A", Some(0.2)).status, "OK");
        assert_eq!(with("F", None).status, "Touches another body");
        assert_eq!(with("D", None).status, "Overlaps another body");
        let mut big = base.clone();
        big.status = "Too big";
        add_gap(&mut big, get("D").expect("gap"), None);
        assert_eq!(big.status, "Too big");

        let a = with("A", Some(0.3));
        let d = with("D", None);
        let data = panel_data(&[a.clone(), d], &p, Some(0.3));
        let cell = |path: &str| data.iter().find(|(k, _)| k == path).map(|(_, v)| v.clone());
        assert_eq!(cell("/bodies/0/gap"), Some(Cell::Text("0.2 to B".into())));
        assert_eq!(cell("/bodies/1/gap"), Some(Cell::Text("overlaps C".into())));
        assert_eq!(
            cell("/bodies/2/status"),
            Some(Cell::Text("Gap below clearance".into()))
        );
        assert_eq!(
            cell("/profile/clearance"),
            Some(Cell::Text("0.3 mm (from the tolerance calibration)".into()))
        );
        assert_eq!(
            reply_gap(&a),
            json!({"body": "B", "distance_mm": 0.2, "overlap": false})
        );
    }

    fn reply_gap(r: &Row) -> Value {
        reply(std::slice::from_ref(r))["bodies"][0]["gap"].clone()
    }

    #[test]
    fn check_line_says_fresh_or_stale() {
        let data = panel_data(&[], &DEFAULT_PROFILE, None);
        assert!(data.contains(&("/profile/state".into(), Cell::Text(FRESH.into()))));
        assert_eq!(
            stale_data(),
            vec![("/profile/state".into(), Cell::Text(t(STALE)))]
        );
    }

    #[test]
    fn a_fixed_table_survives_storage() {
        let cells = panel_data(
            &[row(
                &body([1.0, 1.0, 1.0], 1000.0),
                None,
                [0.0, 0.0, 1.0],
                None,
                &DEFAULT_PROFILE,
            )],
            &DEFAULT_PROFILE,
            None,
        );
        let fixed = Fixed {
            design: mark(&["a"]),
            shape: mark(&["b"]),
            cells,
        };
        let text = fixed.to_stored(400).expect("small");
        let read = |stored: &str, still: bool| {
            Fixed::cells_if(stored, |design, shape| {
                assert_eq!((design, shape), (&*fixed.design, &*fixed.shape));
                Ok::<_, ()>(still)
            })
        };
        assert_eq!(read(&text, true), Ok(Some(fixed.cells.clone())));
        assert_eq!(read(&text, false), Ok(None));
        assert_eq!(read("{}", true), Ok(None));
        assert_eq!(fixed.to_stored(16_000), None);
        let many = Fixed {
            cells: vec![("/bodies/0/body".into(), Cell::Text("x".into())); 1000],
            ..fixed.clone()
        };
        assert_eq!(many.to_stored(400), None);
        let odd = Fixed {
            cells: vec![("/bodies/0/body".into(), Cell::Text("a\u{1e}b".into()))],
            ..many
        };
        assert_eq!(odd.to_stored(400), None);
    }

    #[test]
    fn only_the_design_itself_is_marked() {
        let inspect = |undo: u32, width: &str| {
            json!({
                "undo": undo, "dirty": undo > 0, "revision": undo + 3, "marker": 1,
                "params": [{"name": "w", "expression": width}],
                "timeline": [{"id": 1, "name": "Box", "type": "BoxFeature"}],
            })
            .to_string()
        };
        assert_eq!(authored(&inspect(0, "5 mm")), authored(&inspect(1, "5 mm")));
        assert_ne!(authored(&inspect(0, "5 mm")), authored(&inspect(0, "6 mm")));
        assert_eq!(authored("{}"), None);
        let tricky = r#"{"marker": 2, "name": "a\"}, \"params\": [", "params": [{"n": "]"}], "timeline": []}"#;
        assert_eq!(authored(tricky), Some([r#" [{"n": "]"}]"#, " []", " 2"]));
        assert_eq!(authored(&" ".repeat(MAX_DESIGN_BYTES + 1)), None);
    }

    #[test]
    fn marks_tell_texts_apart() {
        assert_eq!(mark(&["one text", "b"]), mark(&["one text", "b"]));
        assert_ne!(mark(&["ab", "c"]), mark(&["a", "bc"]));
        assert_ne!(mark(&["volume 1000.0"]), mark(&["volume 1000.1"]));
        assert_ne!(mark(&["a"]), mark(&["a\0"]));
    }

    #[test]
    fn suggested_fix_follows_the_status() {
        let p = DEFAULT_PROFILE;
        let up = [0.0, 0.0, 1.0];
        let overhang = |area: f64, height: Option<f64>| {
            Some(Overhang {
                area_mm2: area,
                height_mm: height,
            })
        };
        let tee = row(
            &body([40.0, 20.0, 40.0], 14000.0),
            None,
            up,
            overhang(600.0, None),
            &p,
        );
        assert_eq!(tee.status, "Needs supports");
        assert_eq!(suggested_fix(&tee), Fix::Orient);
        let turned = row(
            &body([40.0, 20.0, 40.0], 14000.0),
            Some("F2"),
            [0.0, 0.0, -1.0],
            overhang(600.0, Some(40.0)),
            &p,
        );
        assert_eq!(suggested_fix(&turned), Fix::PrintableEdges);
        let big = row(&body([230.0, 200.0, 10.0], 1.0), None, up, None, &p);
        assert_eq!(suggested_fix(&big), Fix::Split);
        let ok = row(&body([1.0, 1.0, 1.0], 1.0), None, up, overhang(0.0, None), &p);
        assert_eq!(suggested_fix(&ok), Fix::None);
        let mut open = body([1.0, 1.0, 1.0], 1.0);
        open.closed = false;
        assert_eq!(suggested_fix(&row(&open, None, up, None, &p)), Fix::None);
        let mut touching = ok.clone();
        add_gap(
            &mut touching,
            Gap {
                other: "C".into(),
                distance_mm: 0.0,
                overlap: false,
            },
            None,
        );
        assert_eq!(touching.status, "Touches another body");
        assert_eq!(suggested_fix(&touching), Fix::None);
        assert_eq!(
            [Fix::Orient, Fix::PrintableEdges, Fix::Split, Fix::None].map(Fix::code),
            ["orient", "printable-edges", "split", "none"]
        );
    }

    #[test]
    fn rows_are_named_by_body_and_show_their_fix() {
        let p = DEFAULT_PROFILE;
        let up = [0.0, 0.0, 1.0];
        let mut tee = row(
            &body([40.0, 20.0, 40.0], 14000.0),
            None,
            up,
            Some(Overhang {
                area_mm2: 600.0,
                height_mm: None,
            }),
            &p,
        );
        tee.body = "Tee, left".into();
        let ok = row(&body([1.0, 1.0, 1.0], 1.0), None, up, None, &p);
        let data = panel_data(&[tee, ok], &p, None);
        let get = |path: &str| data.iter().find(|(k, _)| k == path).map(|(_, v)| v.clone());
        assert_eq!(get("/bodies/0/id"), Some(Cell::Text("b:Tee, left".into())));
        assert_eq!(
            get("/bodies/0/fix"),
            Some(Cell::Text("Find best orientation".into()))
        );
        assert_eq!(get("/bodies/1/fix"), Some(Cell::Text("–".into())));
        assert_eq!(get("/bodies/2/id"), Some(Cell::Text("total".into())));
        assert_eq!(body_from_row("b:Tee, left"), Some("Tee, left"));
        assert_eq!(body_from_row("total"), None);
        assert_eq!(body_from_row("b:"), None);
    }

    #[test]
    fn fix_target_comes_from_the_panel_or_a_body() {
        let click = json!({"panel": "preflight", "event": "click", "path": "/bodies", "row": "b:Tee"});
        assert_eq!(fix_target(&click), Ok("Tee".to_string()));
        assert_eq!(fix_target(&json!({"body": "Tee"})), Ok("Tee".to_string()));
        assert_eq!(
            fix_target(&json!({"body": "Tee", "row": "b:Other"})),
            Ok("Tee".to_string())
        );
        for bad in [
            json!({}),
            json!({"panel": "preflight", "event": "click"}),
            json!({"row": "total"}),
            json!({"row": 3}),
            json!({"body": ""}),
            json!([]),
        ] {
            assert!(fix_target(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_table_pick_is_not_a_design_change() {
        assert!(is_ui_event(
            &json!({"panel": "preflight", "event": "select", "path": "/bodies", "row": "b:A"})
        ));
        assert!(!is_ui_event(
            &json!({"design": {"document_id": "d", "revision": "r"}})
        ));
        assert!(!is_ui_event(&json!(null)));
    }

    #[test]
    fn hostile_input_never_panics() {
        for v in [
            json!(null),
            json!([]),
            json!({"bodies": "x"}),
            json!({"bodies": [1, null, {"name": 3}]}),
            json!({"faces": [{"name": "F", "plane_normal": [0, 0, 0]}]}),
        ] {
            let _ = bodies(&v);
            let _ = print_face(&v, "F");
            let _ = up_from_faces(&v, "F");
            let _ = overhang(&v, Some(&v));
            let _ = gaps(&v);
            let _ = Profile::from_stored(&v);
            let _ = Profile::with_params(&v, &v);
            let _ = fix_target(&v);
            let _ = is_ui_event(&v);
        }
        let _ = body_from_row("");
        let _ = body_from_row("b:\u{0}");
    }
}
