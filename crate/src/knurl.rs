//! Knurl: straight grip grooves or raised diamonds around a round outer face, as exact geometry.
//! Pure and testable without the host.
//!
//! Straight: one groove is a cylinder parallel to the face's axis, as long as the face, cut into the
//! body; SolidCraft's circular pattern copies it around the axis. The groove's radius is the
//! depth, or more for a wide pitch, and its centre lies `radius - depth` outside the face, so it
//! sinks exactly `depth` deep. The count is the circumference over the pitch, rounded.
//! Straight grooves print cleanly standing up.
//!
//! Diamond: crossing helical grooves would leave the same diamonds, but SolidCraft needs minutes to
//! cut hundreds of groove crossings. So the face is moved in by the depth, and two columns of
//! diamonds, half a pitch and half a row apart, are extruded outwards and patterned around the axis. Each
//! diamond is a separate small prism with a flat top whose side corners lie on the original
//! radius, so the part never gets thicker. Only whole diamonds are made, stretched slightly along
//! the axis to fill the face. Their edges lean about 30° from the axis, so they print without
//! support with the axis upright.

use std::f64::consts::PI;

use serde_json::{Value, json};

use crate::bottom::{edge_faces, vec3};
use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, tf};

const PITCH: (f64, f64) = (1.0, 5.0);
const DEPTH: (f64, f64) = (0.2, 2.0);
const COUNT: (usize, usize) = (6, 360);
/// A groove is at least this share of the pitch in radius, for a rounder groove.
const ROUNDNESS: f64 = 0.35;
/// The groove's width at the surface may take up at most this share of the pitch.
const MAX_SHARE: f64 = 0.9;

/// The smallest pitch for diamonds: below it neither diamond nor gap is a line wide.
const DIAMOND_MIN_PITCH: f64 = 2.0;
/// Lean of the diamonds' edges from the axis, before they are stretched to fill the face.
const LEAN_DEG: f64 = 30.0;
/// The gap between neighbouring diamonds, as a share of the pitch.
const GAP_SHARE: f64 = 0.3;
/// How far a diamond's prism starts below the lowered face, so that it joins all over.
const ROOT: f64 = 0.2;
/// More diamonds than this take SolidCraft too long (about 30 ms each).
const MAX_DIAMONDS: usize = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Straight,
    Diamond,
}

impl Style {
    fn read(params: &Value) -> Result<Style, PlanError> {
        match params.get("style") {
            None | Some(Value::Null) => Ok(Style::Straight),
            Some(v) => match v.as_str() {
                Some("straight") => Ok(Style::Straight),
                Some("diamond") => Ok(Style::Diamond),
                _ => Err(field("style", "must be `straight` or `diamond`")),
            },
        }
    }

    /// The pitch when none is given.
    fn pitch(self) -> f64 {
        match self {
            Style::Straight => 1.5,
            Style::Diamond => 3.0,
        }
    }
}

/// Dialog patches: the default pitch follows the pattern.
pub fn dialog_patches(values: &Value) -> Value {
    match Style::read(values) {
        Ok(style) => json!({ "pitch": { "default": style.pitch() } }),
        Err(_) => json!({}),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub body: String,
    pub index: u64,
    pub point: [f64; 3],
    pub style: Style,
    pub pitch: f64,
    pub depth: f64,
}

fn number(
    params: &Value,
    key: &'static str,
    default: f64,
    range: (f64, f64),
) -> Result<f64, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
            if n.is_finite() && n >= range.0 && n <= range.1 {
                Ok(n)
            } else {
                Err(field(
                    key,
                    tf("must be between {0} and {1}", &[&range.0, &range.1]),
                ))
            }
        }
    }
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let bad = || field("face", "pick one point on a round outer face");
    let pick = params
        .get("face")
        .and_then(|f| match f {
            Value::Array(a) if a.len() == 1 => a.first(),
            Value::Object(_) => Some(f),
            _ => None,
        })
        .filter(|p| p.get("type").and_then(Value::as_str) == Some("face"))
        .ok_or_else(bad)?;
    let body = pick
        .get("body")
        .and_then(Value::as_str)
        .filter(|b| !b.is_empty())
        .ok_or_else(bad)?;
    let index = pick.get("index").and_then(Value::as_u64).ok_or_else(bad)?;
    let point = vec3(pick.get("point")).ok_or_else(bad)?;
    let style = Style::read(params)?;
    let pitch = number(params, "pitch", style.pitch(), PITCH)?;
    if style == Style::Diamond && pitch < DIAMOND_MIN_PITCH {
        return Err(field(
            "pitch",
            tf("at least {0} mm for diamonds", &[&DIAMOND_MIN_PITCH]),
        ));
    }
    Ok(Request {
        body: body.to_string(),
        index,
        point,
        style,
        pitch,
        depth: number(params, "depth", 0.6, DEPTH)?,
    })
}

/// A round face: its name, a point on its axis, the axis, the radius.
#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    pub name: String,
    pub origin: [f64; 3],
    pub axis: [f64; 3],
    pub radius: f64,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add_scaled(a: [f64; 3], b: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

fn unit(a: [f64; 3]) -> Option<[f64; 3]> {
    let len = dot(a, a).sqrt();
    (len.is_finite() && len > 1e-9).then(|| [a[0] / len, a[1] / len, a[2] / len])
}

/// Face `index` of a `model.faces` reply, when it is a cylinder.
pub fn round_face(faces: &Value, index: u64) -> Option<Round> {
    let f = faces
        .get("faces")?
        .as_array()?
        .iter()
        .find(|f| f.get("index").and_then(Value::as_u64) == Some(index))?;
    let c = f.get("cylinder")?;
    Some(Round {
        name: f.get("name")?.as_str()?.to_string(),
        origin: vec3(c.get("origin"))?,
        axis: unit(vec3(c.get("axis"))?)?,
        radius: c
            .get("radius")?
            .as_f64()
            .filter(|r| r.is_finite() && *r > 0.0)?,
    })
}

/// The face's extent along its axis, from the ends of its edges in a `model.edges` reply.
pub fn extent(edges: &Value, round: &Round) -> Option<(f64, f64)> {
    let mut range: Option<(f64, f64)> = None;
    for e in edges.get("edges")?.as_array()? {
        let Some(name) = e.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !edge_faces(name).contains(&round.name.as_str()) {
            continue;
        }
        for key in ["start", "mid", "end"] {
            if let Some(p) = vec3(e.get(key)) {
                let t = dot(sub(p, round.origin), round.axis);
                range = Some(match range {
                    Some((lo, hi)) => (lo.min(t), hi.max(t)),
                    None => (t, t),
                });
            }
        }
    }
    range.filter(|(lo, hi)| hi - lo > 1e-6)
}

/// The direction from the axis through `p`.
pub fn radial(round: &Round, p: [f64; 3]) -> Option<[f64; 3]> {
    let v = sub(p, round.origin);
    unit(add_scaled(v, round.axis, -dot(v, round.axis)))
}

/// A point just outside the surface at `p`: outside the material for an outer face, inside it
/// for a bore.
pub fn probe(round: &Round, p: [f64; 3]) -> Option<[f64; 3]> {
    let u = radial(round, p)?;
    let t = dot(sub(p, round.origin), round.axis);
    let on_axis = add_scaled(round.origin, round.axis, t);
    Some(add_scaled(on_axis, u, round.radius + 0.01))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Knurl {
    pub groove: Value,
    pub count: usize,
    pub groove_radius: f64,
    pub axis_origin: [f64; 3],
    pub axis: [f64; 3],
}

fn round6(x: f64) -> f64 {
    let r = (x * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

/// The number of grooves or diamond columns around the face, and the pitch that gives exactly.
fn around(r: &Request, round: &Round) -> Result<(usize, f64), PlanError> {
    if r.depth >= round.radius / 2.0 {
        return Err(field(
            "depth",
            tf(
                "at most {0} mm for this diameter",
                &[&decimal(round.radius / 2.0, 2)],
            ),
        ));
    }
    let count = (2.0 * PI * round.radius / r.pitch).round() as usize;
    if !(COUNT.0..=COUNT.1).contains(&count) {
        return Err(field(
            "pitch",
            tf(
                "gives {0} grooves on this diameter; {1} to {2} work",
                &[&count, &COUNT.0, &COUNT.1],
            ),
        ));
    }
    Ok((count, 2.0 * PI * round.radius / count as f64))
}

pub fn plan(r: &Request, round: &Round, (lo, hi): (f64, f64)) -> Result<Knurl, PlanError> {
    let (count, pitch) = around(r, round)?;
    let g = r.depth.max(ROUNDNESS * pitch);
    let width = 2.0 * (2.0 * g * r.depth - r.depth * r.depth).sqrt();
    if width > MAX_SHARE * pitch {
        return Err(field(
            "depth",
            tf(
                "too deep for this pitch: the grooves would merge. At most {0} mm.",
                &[&decimal(max_depth(pitch), 2)],
            ),
        ));
    }
    let u = radial(round, r.point)
        .ok_or_else(|| field("face", "pick one point on a round outer face"))?;
    let start = add_scaled(round.origin, round.axis, lo);
    let base = add_scaled(start, u, round.radius + g - r.depth);
    let groove = json!({
        "base": base.map(round6),
        "axis": round.axis.map(round6),
        "radius": round6(g),
        "height": round6(hi - lo),
        "operation": "cut",
        "targets": [r.body],
        "name": "Knurl groove",
    });
    Ok(Knurl {
        groove,
        count,
        groove_radius: g,
        axis_origin: start.map(round6),
        axis: round.axis.map(round6),
    })
}

/// The deepest groove whose width stays within the share of `pitch`. While the groove's radius
/// is the pitch share (`ROUNDNESS` < `MAX_SHARE` / 2) its width never reaches the limit; once
/// the depth exceeds that radius the radius is the depth and the width 2 · depth.
fn max_depth(pitch: f64) -> f64 {
    MAX_SHARE * pitch / 2.0
}

pub fn pattern_call(k: &Knurl, groove_feature: &str) -> Value {
    circular(
        &[groove_feature.to_string()],
        k.axis_origin,
        k.axis,
        k.count,
    )
}

fn circular(features: &[String], origin: [f64; 3], axis: [f64; 3], count: usize) -> Value {
    json!({
        "features": features,
        "axis": { "origin": origin, "dir": axis },
        "count": count,
        "name": "Knurl",
    })
}

/// One column of diamonds: a sketch on a plane along the axis, and its extrusion outwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub sketch: Value,
    /// The corners of each diamond in the sketch: x around the face, y along the axis.
    pub outlines: Vec<[[f64; 2]; 4]>,
    pub distance: f64,
}

/// A diamond knurl: move the face in, extrude both columns, pattern them around the axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Diamonds {
    pub offset: Value,
    pub columns: Vec<Column>,
    /// Pairs of columns around the axis.
    pub count: usize,
    pub axis_origin: [f64; 3],
    pub axis: [f64; 3],
    /// Points just below where each diamond stands: all must be inside the body.
    pub under: Vec<[f64; 3]>,
    /// Points just off the face above each diamond: all must be outside it.
    pub above: Vec<[f64; 3]>,
}

impl Diamonds {
    pub fn total(&self) -> usize {
        self.count * self.columns.iter().map(|c| c.outlines.len()).sum::<usize>()
    }
}

pub fn plan_diamonds(
    r: &Request,
    round: &Round,
    (lo, hi): (f64, f64),
) -> Result<Diamonds, PlanError> {
    let (count, pitch) = around(r, round)?;
    if r.depth > max_depth(pitch) {
        return Err(field(
            "depth",
            tf(
                "too deep for this pitch: at most {0} mm",
                &[&decimal(max_depth(pitch), 2)],
            ),
        ));
    }
    // The lattice cell is `pitch` wide and `tall` high; a diamond fills `share` of it each way.
    // The rows are half a cell apart: row 0, 2, … in one column, 1, 3, … in the next.
    let gap = GAP_SHARE * pitch;
    let share = |tall: f64| 1.0 - gap * ((1.0 / pitch).powi(2) + (1.0 / tall).powi(2)).sqrt();
    let nominal = pitch / LEAN_DEG.to_radians().tan();
    // Half a gap stays free at each end of the face.
    let room = hi - lo - gap;
    let steps = ((room / nominal - share(nominal)) * 2.0 + 1e-9).floor();
    if steps < 1.0 {
        return Err(field(
            "pitch",
            tf(
                "too coarse for a face {0} mm long: two rows of diamonds must fit",
                &[&decimal(hi - lo, 2)],
            ),
        ));
    }
    let mut tall = nominal;
    for _ in 0..20 {
        tall = room / (steps / 2.0 + share(tall));
    }
    let (half_w, half_h) = (pitch / 2.0 * share(tall), tall / 2.0 * share(tall));
    // A flat top: its side corners on the original radius, its middle a little below.
    let top = (round.radius.powi(2) - half_w.powi(2)).max(0.0).sqrt();
    let floor = round.radius - r.depth;
    if top - floor < r.depth / 2.0 {
        return Err(field(
            "pitch",
            tf(
                "too coarse for this diameter at {0} mm depth: use a finer pitch or more depth",
                &[&decimal(r.depth, 2)],
            ),
        ));
    }
    let rows = steps as usize + 1;
    if count * rows > MAX_DIAMONDS {
        return Err(field(
            "pitch",
            tf(
                "gives {0} diamonds; at most {1} work. Use a coarser pitch.",
                &[&(count * rows), &MAX_DIAMONDS],
            ),
        ));
    }
    let u = radial(round, r.point)
        .ok_or_else(|| field("face", "pick one point on a round outer face"))?;
    let v = cross(round.axis, u);
    let start = add_scaled(round.origin, round.axis, lo);
    let bottom = gap / 2.0 + half_h;
    // The prisms start inside the lowered body over their whole width.
    let root = (floor.powi(2) - half_w.powi(2)).max(0.0).sqrt() - ROOT;
    // `turn` in pitches around the axis from the picked point.
    let outward = |turn: f64| {
        let angle = 2.0 * PI * turn / count as f64;
        add_scaled(u.map(|c| c * angle.cos()), v, angle.sin())
    };
    let (mut columns, mut under, mut above) = (Vec::new(), Vec::new(), Vec::new());
    for column in 0..2 {
        let shift = column as f64 / 2.0;
        let out = outward(shift);
        let mut outlines = Vec::new();
        for row in (column..rows).step_by(2) {
            let y = bottom + row as f64 * tall / 2.0;
            outlines.push(
                [
                    [half_w, y],
                    [0.0, y + half_h],
                    [-half_w, y],
                    [0.0, y - half_h],
                ]
                .map(|p| p.map(round6)),
            );
            let on_axis = add_scaled(start, round.axis, y);
            for i in 0..count {
                let out = outward(i as f64 + shift);
                under.push(add_scaled(on_axis, out, floor - ROOT).map(round6));
                above.push(add_scaled(on_axis, out, round.radius + 0.01).map(round6));
            }
        }
        columns.push(Column {
            sketch: json!({
                "plane": {
                    "origin": add_scaled(start, out, root).map(round6),
                    "x_dir": cross(round.axis, out),
                    "y_dir": round.axis,
                },
            }),
            outlines,
            distance: round6(top - root),
        });
    }
    Ok(Diamonds {
        offset: json!({ "body": r.body, "faces": [r.point], "distance": -r.depth }),
        columns,
        count,
        axis_origin: start.map(round6),
        axis: round.axis.map(round6),
        under,
        above,
    })
}

pub fn outline_call(sketch: &Value, corners: &[[f64; 2]; 4]) -> Value {
    json!({ "sketch": sketch, "points": corners, "closed": true })
}

pub fn extrude_call(r: &Request, column: &Column, sketch: &Value) -> Value {
    json!({
        "sketch": sketch,
        "distance": column.distance,
        "operation": "join",
        "targets": [r.body],
    })
}

pub fn diamond_pattern_call(d: &Diamonds, features: &[String]) -> Value {
    circular(features, d.axis_origin, d.axis, d.count)
}

pub fn diamond_reply(r: &Request, d: &Diamonds) -> Value {
    json!({
        "body": r.body,
        "style": "diamond",
        "diamonds": d.total(),
        "depth": r.depth,
    })
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn reply(r: &Request, k: &Knurl) -> Value {
    json!({
        "body": r.body,
        "style": "straight",
        "grooves": k.count,
        "depth": r.depth,
        "groove_radius": round6(k.groove_radius),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knob() -> (Value, Value) {
        let faces = json!({"faces": [
            {"index": 3, "name": "F2:side", "cylinder": {"axis": [0, 0, 2], "origin": [0, 0, 5], "radius": 10}},
            {"index": 4, "name": "F2:top", "plane_normal": [0, 0, 1]}
        ]});
        let edges = json!({"edges": [
            {"name": "F1:top|F2:side", "start": [8, 6, 5], "mid": [-8, -6, 5], "end": [8, 6, 5]},
            {"name": "F2:side", "start": [8, 6, 5], "mid": [8, 6, 15], "end": [8, 6, 25]},
            {"name": "F2:side|F2:top", "start": [8, 6, 25], "mid": [-8, -6, 25], "end": [8, 6, 25]},
            {"name": "F1:side|F1:top", "start": [12, 9, 5], "end": [12, 9, 0]}
        ]});
        (faces, edges)
    }

    fn pick() -> Value {
        json!({"face": [{"type": "face", "body": "Knob", "index": 3, "point": [10, 0, 12]}]})
    }

    #[test]
    fn grooves_around_the_knob() {
        let (faces, edges) = knob();
        let round = round_face(&faces, 3).expect("round");
        assert_eq!(round.axis, [0.0, 0.0, 1.0]);
        assert_eq!(extent(&edges, &round), Some((0.0, 20.0)));
        let r = request(&pick()).expect("request");
        let k = plan(&r, &round, (0.0, 20.0)).expect("knurl");
        // 2π·10 / 1.5 = 41.9 → 42 grooves; radius max(0.6, 0.35 · 1.496) = 0.6, centred on the face
        assert_eq!(k.count, 42);
        assert_eq!(k.groove["radius"], json!(0.6));
        assert_eq!(k.groove["base"], json!([10.0, 0.0, 5.0]));
        assert_eq!(k.groove["height"], json!(20.0));
        assert_eq!(
            pattern_call(&k, "Knurl groove")["axis"]["origin"],
            json!([0.0, 0.0, 5.0])
        );
        assert_eq!(probe(&round, [10.0, 0.0, 12.0]), Some([10.01, 0.0, 12.0]));
        assert_eq!(round_face(&faces, 4), None);
        assert_eq!(reply(&r, &k)["grooves"], json!(42));
    }

    #[test]
    fn coarse_pitch_gives_a_rounder_groove() {
        let (faces, _) = knob();
        let round = round_face(&faces, 3).expect("round");
        let mut p = pick();
        p["pitch"] = json!(3);
        p["depth"] = json!(0.5);
        let k = plan(&request(&p).expect("request"), &round, (0.0, 20.0)).expect("knurl");
        assert_eq!(k.count, 21);
        let pitch = 2.0 * PI * 10.0 / 21.0;
        assert!((k.groove_radius - 0.35 * pitch).abs() < 1e-9);
        // its centre lies radius − depth outside the face
        let x = k.groove["base"][0].as_f64().unwrap_or_default();
        assert!((x - (10.0 + k.groove_radius - 0.5)).abs() < 1e-6);
    }

    fn diamond(extra: Value) -> Result<Diamonds, PlanError> {
        let (faces, _) = knob();
        let round = round_face(&faces, 3).expect("round");
        let mut p = pick();
        p["style"] = json!("diamond");
        for (k, v) in extra.as_object().expect("object") {
            p[k] = v.clone();
        }
        plan_diamonds(&request(&p)?, &round, (0.0, 20.0))
    }

    #[test]
    fn diamonds_fill_the_face_and_stay_within_it() {
        let d = diamond(json!({})).expect("diamonds");
        // 2π·10 / 3 = 20.9 → 21 pairs of columns; 7 rows, 4 in one column and 3 in the other
        assert_eq!(d.count, 21);
        let rows: Vec<usize> = d.columns.iter().map(|c| c.outlines.len()).collect();
        assert_eq!(rows, [4, 3]);
        assert_eq!(d.total(), 147);
        assert_eq!((d.under.len(), d.above.len()), (147, 147));
        assert_eq!(d.offset["distance"], json!(-0.6));
        let gap = GAP_SHARE * 2.0 * PI * 10.0 / 21.0;
        let ys = |f: fn(f64, f64) -> f64, from: f64| {
            d.columns
                .iter()
                .flat_map(|c| c.outlines.iter().flatten())
                .fold(from, |m, p| f(m, p[1]))
        };
        assert!((ys(f64::min, 99.0) - gap / 2.0).abs() < 1e-5);
        assert!((ys(f64::max, 0.0) - (20.0 - gap / 2.0)).abs() < 1e-5);
        for c in &d.columns {
            // the top's side corners lie on the original radius
            let o = vec3(c.sketch["plane"].get("origin")).expect("origin");
            let top = (o[0] * o[0] + o[1] * o[1]).sqrt() + c.distance;
            let w = c.outlines[0][0][0];
            assert!((top.hypot(w) - 10.0).abs() < 1e-5);
            // the prism starts inside the lowered body
            assert!((top - c.distance).hypot(w) < 9.4);
        }
        // the gap between two neighbouring diamonds is the wanted one
        let (a, b) = (d.columns[0].outlines[0], d.columns[1].outlines[0]);
        let half_pitch = PI * 10.0 / 21.0;
        let (w, h) = (a[0][0], a[1][1] - a[0][1]);
        let (dx, dy) = (half_pitch, b[0][1] - a[0][1]);
        let between = (dx / w + dy / h - 2.0) / (1.0 / w).hypot(1.0 / h);
        assert!((between - gap).abs() < 1e-5, "{between} {gap}");
    }

    #[test]
    fn diamond_calls_for_the_host() {
        let d = diamond(json!({})).expect("diamonds");
        let r = request(&pick()).expect("request");
        let column = &d.columns[0];
        let line = outline_call(&json!(4), &column.outlines[0]);
        assert_eq!(
            (&line["sketch"], &line["closed"]),
            (&json!(4), &json!(true))
        );
        assert_eq!(line["points"].as_array().map(Vec::len), Some(4));
        let extrude = extrude_call(&r, column, &json!(4));
        assert_eq!(extrude["operation"], json!("join"));
        assert_eq!(extrude["targets"], json!(["Knob"]));
        let pattern = diamond_pattern_call(&d, &["A".into(), "B".into()]);
        assert_eq!(pattern["features"], json!(["A", "B"]));
        assert_eq!(pattern["count"], json!(21));
        assert_eq!(diamond_reply(&r, &d)["diamonds"], json!(147));
    }

    #[test]
    fn diamonds_that_do_not_fit_are_refused() {
        let bad = |extra: Value| match diamond(extra).expect_err("refused") {
            PlanError::Field { field, .. } => field,
        };
        assert_eq!(bad(json!({"pitch": 1.5})), "pitch");
        assert_eq!(bad(json!({"depth": 1.5})), "depth");
        assert_eq!(bad(json!({"style": "wavy"})), "style");
        let round = Round {
            name: "F2:side".into(),
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 10.0,
        };
        let mut p = pick();
        p["style"] = json!("diamond");
        let r = request(&p).expect("request");
        // too short for two rows, and far too many diamonds
        assert!(plan_diamonds(&r, &round, (0.0, 6.0)).is_err());
        assert!(plan_diamonds(&r, &round, (0.0, 200.0)).is_err());
        // a small diameter: the flat tops would sink into the lowered face
        let thin = Round {
            radius: 3.0,
            ..round
        };
        let shallow = Request { depth: 0.2, ..r };
        assert!(plan_diamonds(&shallow, &thin, (0.0, 20.0)).is_err());
    }

    #[test]
    fn the_default_pitch_follows_the_pattern() {
        let d = |v: Value| dialog_patches(&v)["pitch"]["default"].clone();
        assert_eq!(d(json!({})), json!(1.5));
        assert_eq!(d(json!({"style": "diamond"})), json!(3.0));
    }

    #[test]
    fn refuses_what_does_not_fit() {
        let (faces, _) = knob();
        let round = round_face(&faces, 3).expect("round");
        for (k, v) in [("depth", json!(1.5)), ("pitch", json!(1.0))] {
            let mut p = pick();
            p[k] = v;
            if let Ok(r) = request(&p) {
                // 1.5 deep on a 1.5 pitch merges; pitch 1 with the default depth too
                assert!(plan(&r, &round, (0.0, 20.0)).is_err(), "{k}");
            }
        }
        let tiny = Round {
            radius: 0.5,
            ..round.clone()
        };
        assert!(plan(&request(&pick()).expect("request"), &tiny, (0.0, 1.0)).is_err());
        assert!(request(&json!({"face": []})).is_err());
        assert!(max_depth(1.5) > 0.6 && max_depth(1.5) < 0.7);
    }
}
