//! Splitting parts that are too big for the printer, pure and testable without the host.
//!
//! A body is cut by planes square to X, Y and Z into equal pieces that fit the printer profile's
//! build volume, printed as modelled (+Z up). Footprint: the plate minus a margin on each side,
//! and the body may be turned 90° on the plate when that needs fewer pieces. Height: the whole
//! build height.
//!
//! Dowel holes keep the pieces aligned when they are glued. They are drilled across each cut
//! plane before splitting, so both pieces get one half. Positions come from the host's exact
//! `inspect.classify_points`: a position counts only when a ring around the hole, a wall's width
//! out, is inside the material along the whole hole. Each face between two pieces gets up to two,
//! as far apart as possible.

use crate::i18n::{decimal, t, tf};
use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::preflight::Profile;

const MAX_BODIES: usize = 16;
/// More pieces than this for one body is refused.
pub const MAX_PIECES: usize = 64;
const MARGIN: (f64, f64) = (0.0, 50.0);
const DIAMETER: (f64, f64) = (1.0, 20.0);
const DEPTH: (f64, f64) = (2.0, 50.0);
const DEFAULT_MARGIN: f64 = 5.0;
const DEFAULT_PIN: f64 = 5.0;
const DEFAULT_DEPTH: f64 = 8.0;
/// Clearance added to the dowel when no clearance is saved, in mm (diameter).
pub const DEFAULT_CLEARANCE: f64 = 0.3;
/// Material around a dowel hole, in mm.
const WALL: f64 = 1.5;
/// Candidate positions per side of a cut face, finer each round until two positions fit.
pub const GRIDS: [usize; 3] = [5, 9, 17];
/// Ring points around each probe.
const RING: usize = 8;
/// Points per `inspect.classify_points` call.
pub const CHUNK: usize = 256;
/// A plane closer than this to a piece's side does not cut it.
const EPS: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dowels {
    None,
    Filament,
    Pins,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub bodies: Vec<String>,
    pub margin: f64,
    pub split_height: bool,
    pub dowels: Dowels,
    /// For pins: the pin's diameter.
    pub pin_diameter: f64,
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

fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// The picked bodies' names, each once, from a `bodies` selection (1 to 16).
pub fn bodies(params: &Value) -> Result<Vec<String>, PlanError> {
    let picks = params
        .get("bodies")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| field("bodies", "pick at least one body"))?;
    if picks.len() > MAX_BODIES {
        return Err(field("bodies", "at most 16 bodies at once"));
    }
    let mut bodies: Vec<String> = Vec::with_capacity(picks.len());
    for pick in picks {
        let name = match pick {
            Value::String(name) => Some(name.as_str()),
            Value::Object(_) => match pick.get("type").and_then(Value::as_str) {
                Some("body") => pick.get("name").and_then(Value::as_str),
                Some("face") | Some("edge") => pick.get("body").and_then(Value::as_str),
                _ => None,
            },
            _ => None,
        }
        .filter(|n| !n.is_empty())
        .ok_or_else(|| field("bodies", "pick bodies only"))?;
        if !bodies.iter().any(|b| b == name) {
            bodies.push(name.to_string());
        }
    }
    Ok(bodies)
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let bodies = bodies(params)?;
    let dowels = match params.get("dowels") {
        None | Some(Value::Null) => Dowels::Filament,
        Some(Value::String(s)) if s == "filament" => Dowels::Filament,
        Some(Value::String(s)) if s == "pins" => Dowels::Pins,
        Some(Value::String(s)) if s == "none" => Dowels::None,
        Some(_) => return Err(field("dowels", "must be `filament`, `pins` or `none`")),
    };
    let split_height = match params.get("split_height") {
        None | Some(Value::Null) => true,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field("split_height", "must be true or false"))?,
    };
    Ok(Request {
        bodies,
        margin: number(params, "margin", DEFAULT_MARGIN, MARGIN)?,
        split_height,
        dowels,
        pin_diameter: number(params, "pin_diameter", DEFAULT_PIN, DIAMETER)?,
        depth: number(params, "dowel_depth", DEFAULT_DEPTH, DEPTH)?,
    })
}

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bbox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Bbox {
    pub fn size(&self) -> [f64; 3] {
        [0, 1, 2].map(|i| self.max[i] - self.min[i])
    }
}

fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut out = [0.0; 3];
    for (o, c) in out.iter_mut().zip(a) {
        *o = c.as_f64().filter(|x| x.is_finite())?;
    }
    Some(out)
}

/// Every body's bounding box in an `inspect.measure` reply.
pub fn bboxes(measure: &Value) -> Vec<(String, Bbox)> {
    measure
        .get("bodies")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|b| {
            let name = b.get("name")?.as_str()?.to_string();
            let bbox = b.get("bbox")?;
            Some((
                name,
                Bbox {
                    min: vec3(bbox.get("min"))?,
                    max: vec3(bbox.get("max"))?,
                },
            ))
        })
        .collect()
}

/// Where a body is cut: the planes' positions along X, Y and Z.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub planes: [Vec<f64>; 3],
    /// The pieces lie on the plate turned 90°.
    pub turned: bool,
    /// The body is taller than the printer and the height was not split.
    pub too_tall: bool,
}

impl Plan {
    pub fn pieces(&self) -> usize {
        self.planes.iter().map(|p| p.len() + 1).product()
    }

    /// Every plane, X first: (axis, position).
    pub fn all(&self) -> Vec<(usize, f64)> {
        (0..3)
            .flat_map(|a| self.planes[a].iter().map(move |&c| (a, c)))
            .collect()
    }
}

/// How many equal pieces `size` needs to fit in `room`.
fn count(size: f64, room: f64) -> usize {
    if size <= room + 1e-9 {
        1
    } else {
        (size / room).ceil() as usize
    }
}

fn cuts(min: f64, size: f64, n: usize) -> Vec<f64> {
    (1..n)
        .map(|k| round(min + size * k as f64 / n as f64))
        .collect()
}

pub fn plan(bbox: &Bbox, profile: &Profile, request: &Request) -> Result<Plan, PlanError> {
    let room_x = profile.bed_x - 2.0 * request.margin;
    let room_y = profile.bed_y - 2.0 * request.margin;
    if room_x < 5.0 || room_y < 5.0 {
        return Err(field("margin", "leaves less than 5 mm of the build plate"));
    }
    let s = bbox.size();
    let straight = (count(s[0], room_x), count(s[1], room_y));
    let turned = (count(s[0], room_y), count(s[1], room_x));
    let use_turned = turned.0 * turned.1 < straight.0 * straight.1;
    let (nx, ny) = if use_turned { turned } else { straight };
    let tall = s[2] > profile.bed_z + 1e-9;
    let nz = if request.split_height {
        count(s[2], profile.bed_z)
    } else {
        1
    };
    let plan = Plan {
        planes: [
            cuts(bbox.min[0], s[0], nx),
            cuts(bbox.min[1], s[1], ny),
            cuts(bbox.min[2], s[2], nz),
        ],
        turned: use_turned,
        too_tall: tall && !request.split_height,
    };
    if plan.pieces() > MAX_PIECES {
        return Err(field(
            "bodies",
            tf(
                "would make {0} pieces; at most {1}",
                &[&plan.pieces(), &MAX_PIECES],
            ),
        ));
    }
    Ok(plan)
}

/// The dowel hole's diameter and the depth on each side, shortened so that holes from the two
/// ends of a piece never meet.
pub fn hole(
    request: &Request,
    profile: &Profile,
    clearance: f64,
    plan: &Plan,
    bbox: &Bbox,
) -> Option<(f64, f64)> {
    if plan.pieces() == 1 {
        return None;
    }
    let dowel = match request.dowels {
        Dowels::None => return None,
        Dowels::Filament => profile.filament_diameter,
        Dowels::Pins => request.pin_diameter,
    };
    let s = bbox.size();
    let shortest = (0..3)
        .filter(|&a| !plan.planes[a].is_empty())
        .map(|a| s[a] / (plan.planes[a].len() + 1) as f64)
        .fold(f64::INFINITY, f64::min);
    let depth = request.depth.min((shortest - 2.0) / 2.0);
    (depth >= 1.0).then(|| (round(dowel + clearance), round(depth)))
}

/// The rectangles of a cut face between pieces: for a plane square to `axis`, the cells that the
/// other axes' planes divide the body's extent into, as (min, max) over the two other axes.
/// Sides on another cut plane move in by `keep` (the depth of that plane's own dowel holes plus a
/// wall, see `keep`), so that holes across two planes never meet.
pub fn cells(bbox: &Bbox, plan: &Plan, axis: usize, keep: f64) -> Vec<([f64; 2], [f64; 2])> {
    let (u, v) = others(axis);
    let edges = |a: usize| {
        let mut e = vec![bbox.min[a]];
        e.extend(plan.planes[a].iter().copied());
        e.push(bbox.max[a]);
        e
    };
    let (eu, ev) = (edges(u), edges(v));
    let inner = |e: &[f64], k: usize| k > 0 && k < e.len() - 1;
    let lo = |e: &[f64], k: usize| if inner(e, k) { e[k] + keep } else { e[k] };
    let hi = |e: &[f64], k: usize| if inner(e, k) { e[k] - keep } else { e[k] };
    let mut out = Vec::new();
    for i in 0..eu.len() - 1 {
        for j in 0..ev.len() - 1 {
            out.push(([lo(&eu, i), lo(&ev, j)], [hi(&eu, i + 1), hi(&ev, j + 1)]));
        }
    }
    out
}

/// How far dowel positions stay from a crossing cut: that cut's holes reach `depth` into the
/// piece, and a wall stays between them.
pub fn keep(depth: f64) -> f64 {
    depth + WALL
}

fn others(axis: usize) -> (usize, usize) {
    match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

/// A dowel position on a cut plane and the points that must be inside the material for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub center: [f64; 3],
    pub probes: Vec<[f64; 3]>,
}

/// Candidate positions in one cell of a cut face, `grid` × `grid`, kept a wall's width from the
/// cell's sides.
pub fn candidates(
    axis: usize,
    at: f64,
    cell: ([f64; 2], [f64; 2]),
    diameter: f64,
    depth: f64,
    grid: usize,
) -> Vec<Candidate> {
    let (u, v) = others(axis);
    let reach = diameter / 2.0 + WALL;
    let (lo, hi) = cell;
    let span = [hi[0] - lo[0] - 2.0 * reach, hi[1] - lo[1] - 2.0 * reach];
    if span[0] < 0.0 || span[1] < 0.0 {
        return Vec::new();
    }
    let steps = |s: f64| if s < 1.0 { 1 } else { grid.max(2) };
    let (nu, nv) = (steps(span[0]), steps(span[1]));
    let pos = |k: usize, n: usize, lo: f64, s: f64| {
        if n == 1 {
            lo + reach + s / 2.0
        } else {
            lo + reach + s * k as f64 / (n - 1) as f64
        }
    };
    let mut out = Vec::with_capacity(nu * nv);
    for i in 0..nu {
        for j in 0..nv {
            let mut c = [0.0; 3];
            c[axis] = at;
            c[u] = round(pos(i, nu, lo[0], span[0]));
            c[v] = round(pos(j, nv, lo[1], span[1]));
            let mut probes = Vec::with_capacity(3 * (RING + 1) + 2);
            // A wall beyond each end of the hole, so that it never breaks into a cavity.
            for t in [-(depth + WALL), depth + WALL] {
                let mut p = c;
                p[axis] = at + t;
                probes.push(p);
            }
            for t in [-depth, 0.0, depth] {
                let mut p = c;
                p[axis] = at + t;
                probes.push(p);
                for k in 0..RING {
                    let angle = std::f64::consts::TAU * k as f64 / RING as f64;
                    let mut q = p;
                    q[u] += reach * angle.cos();
                    q[v] += reach * angle.sin();
                    probes.push(q);
                }
            }
            out.push(Candidate { center: c, probes });
        }
    }
    out
}

/// Whether each answer of an `inspect.classify_points` reply is inside the material.
pub fn inside(reply: &Value) -> Vec<bool> {
    reply
        .get("results")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|r| r.get("class").and_then(Value::as_str) == Some("inside"))
        .collect()
}

/// Up to two usable positions, as far apart as possible. `ok` holds one flag per probe, in the
/// order of the candidates' probes.
pub fn choose(candidates: &[Candidate], ok: &[bool]) -> Vec<[f64; 3]> {
    let mut good = Vec::new();
    let mut at = 0;
    for c in candidates {
        let n = c.probes.len();
        if ok.get(at..at + n).is_some_and(|f| f.iter().all(|&b| b)) {
            good.push(c.center);
        }
        at += n;
    }
    let dist = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>();
    let mut best: Option<(f64, usize, usize)> = None;
    for i in 0..good.len() {
        for j in i + 1..good.len() {
            let d = dist(good[i], good[j]);
            if best.is_none_or(|b| d > b.0) {
                best = Some((d, i, j));
            }
        }
    }
    match best {
        Some((_, i, j)) => vec![good[i], good[j]],
        None => good.into_iter().take(1).collect(),
    }
}

/// The calls that classify the probes, at most `CHUNK` points each.
pub fn classify_calls(body: &str, candidates: &[Candidate]) -> Vec<Value> {
    let points: Vec<[f64; 3]> = candidates
        .iter()
        .flat_map(|c| c.probes.iter().copied())
        .collect();
    points
        .chunks(CHUNK)
        .map(|chunk| json!({ "body": body, "points": chunk }))
        .collect()
}

/// Whether `inspect.measure` calls the body closed (a solid); true when it does not say.
pub fn closed(measure: &Value, name: &str) -> bool {
    measure
        .get("bodies")
        .and_then(Value::as_array)
        .and_then(|a| {
            a.iter()
                .find(|b| b.get("name").and_then(Value::as_str) == Some(name))
        })
        .and_then(|b| b.get("closed"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Why a split body gets no dowel holes although they were asked for.
pub fn no_dowels(
    request: &Request,
    plan: &Plan,
    hole: Option<(f64, f64)>,
    closed: bool,
) -> Option<&'static str> {
    if request.dowels == Dowels::None || plan.pieces() == 1 {
        None
    } else if !closed {
        Some("not a closed solid: no dowel holes")
    } else if hole.is_none() {
        Some("pieces too short for dowel holes")
    } else {
        None
    }
}

/// The cylinder that drills a dowel hole across a cut plane.
pub fn drill_call(body: &str, axis: usize, center: [f64; 3], diameter: f64, depth: f64) -> Value {
    let mut base = center;
    base[axis] = round(center[axis] - depth);
    let mut dir = [0.0; 3];
    dir[axis] = 1.0;
    json!({
        "base": base,
        "axis": dir,
        "diameter": diameter,
        "height": round(2.0 * depth),
        "operation": "cut",
        "targets": [body],
        "name": "Dowel hole",
    })
}

/// The pieces a plane cuts, from the current bounding boxes.
pub fn crossed(pieces: &[String], boxes: &[(String, Bbox)], axis: usize, at: f64) -> Vec<String> {
    pieces
        .iter()
        .filter(|p| {
            boxes
                .iter()
                .any(|(n, b)| n == *p && b.min[axis] < at - EPS && b.max[axis] > at + EPS)
        })
        .cloned()
        .collect()
}

pub fn split_call(body: &str, axis: usize, at: f64) -> Value {
    let mut origin = [0.0; 3];
    origin[axis] = at;
    let mut normal = [0.0; 3];
    normal[axis] = 1.0;
    json!({ "body": body, "plane": { "origin": origin, "normal": normal }, "name": "Split for printer" })
}

/// The new bodies a feature's reply names.
pub fn created(reply: &Value) -> Vec<String> {
    reply
        .get("created_bodies")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The reply for one body.
#[allow(clippy::too_many_arguments)]
pub fn body_reply(
    body: &str,
    plan: &Plan,
    pieces: &[String],
    boxes: &[(String, Bbox)],
    dowels: usize,
    faces_without: usize,
    hole: Option<(f64, f64)>,
    request: &Request,
    no_dowels: Option<&str>,
) -> Value {
    let sizes: Vec<Value> = pieces
        .iter()
        .filter_map(|p| {
            let b = boxes.iter().find(|(n, _)| n == p)?.1;
            Some(json!({ "name": p, "size": b.size().map(round) }))
        })
        .collect();
    let mut notes = Vec::new();
    if plan.turned {
        notes.push(t("turn the pieces 90° on the build plate"));
    }
    if plan.too_tall {
        notes.push(t("taller than the printer; allow height splitting"));
    }
    if let Some(why) = no_dowels {
        notes.push(t(why));
    }
    if faces_without > 0 {
        notes.push(tf(
            "{0} cut face(s) had no room for a dowel",
            &[&faces_without],
        ));
    }
    if let (Some((d, depth)), true) = (hole, dowels > 0) {
        notes.push(match request.dowels {
            Dowels::Pins => tf(
                "print {0} pin(s) Ø {1} mm, {2} mm long",
                &[
                    &dowels,
                    &decimal(request.pin_diameter, 3),
                    &decimal(2.0 * depth - 1.0, 3),
                ],
            ),
            _ => tf(
                "cut {0} filament piece(s) {1} mm long; holes Ø {2} mm",
                &[&dowels, &decimal(2.0 * depth - 1.0, 3), &decimal(d, 3)],
            ),
        });
    }
    json!({
        "body": body,
        "pieces": pieces.len(),
        "planes": { "x": plan.planes[0], "y": plan.planes[1], "z": plan.planes[2] },
        "dowels": dowels,
        "hole": hole.map(|(d, depth)| json!({ "diameter": d, "depth": depth })),
        "turned": plan.turned,
        "parts": sizes,
        "notes": notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preflight::DEFAULT_PROFILE;

    fn beam(x: f64, y: f64, z: f64) -> Bbox {
        Bbox {
            min: [0.0; 3],
            max: [x, y, z],
        }
    }

    fn req(p: Value) -> Request {
        request(&p).expect("request")
    }

    #[test]
    fn request_defaults() {
        let r = req(json!({"bodies": [{"type": "body", "name": "Beam"}, "Beam"]}));
        assert_eq!(r.bodies, vec!["Beam".to_string()]);
        assert_eq!(
            (r.margin, r.split_height, r.dowels, r.depth),
            (5.0, true, Dowels::Filament, 8.0)
        );
    }

    #[test]
    fn request_refuses_bad_input() {
        for p in [
            json!({}),
            json!({"bodies": []}),
            json!({"bodies": [{"type": "vertex"}]}),
            json!({"bodies": ["A"], "dowels": "nails"}),
            json!({"bodies": ["A"], "margin": -1}),
            json!({"bodies": ["A"], "dowel_depth": 1e9}),
            json!({"bodies": ["A"], "split_height": "yes"}),
        ] {
            assert!(request(&p).is_err(), "{p}");
        }
    }

    #[test]
    fn fits_as_is() {
        let p = plan(
            &beam(200.0, 100.0, 50.0),
            &DEFAULT_PROFILE,
            &req(json!({"bodies": ["B"]})),
        )
        .expect("plan");
        assert_eq!(p.pieces(), 1);
    }

    #[test]
    fn long_beam_in_two() {
        // room 220 - 2 * 5 = 210; 300 / 210 -> 2 pieces of 150
        let p = plan(
            &beam(300.0, 50.0, 20.0),
            &DEFAULT_PROFILE,
            &req(json!({"bodies": ["B"]})),
        )
        .expect("plan");
        assert_eq!(p.planes, [vec![150.0], vec![], vec![]]);
        assert_eq!(p.all(), vec![(0, 150.0)]);
        assert!(!p.turned);
    }

    #[test]
    fn turning_saves_pieces() {
        let mut profile = DEFAULT_PROFILE;
        profile.bed_x = 300.0;
        profile.bed_y = 150.0;
        // 250 x 280: straight 1 x 2, turned (250 <= 140? no: 2) x (280 <= 290: 1) -> 2 as well;
        // 120 x 280: straight 1 x 2, turned 1 x 1
        let p = plan(
            &beam(120.0, 280.0, 10.0),
            &profile,
            &req(json!({"bodies": ["B"]})),
        )
        .expect("plan");
        assert_eq!(p.pieces(), 1);
        assert!(p.turned);
    }

    #[test]
    fn tall_part() {
        let r = req(json!({"bodies": ["B"]}));
        let p = plan(&beam(100.0, 100.0, 600.0), &DEFAULT_PROFILE, &r).expect("plan");
        assert_eq!(p.planes[2], vec![200.0, 400.0]);
        let r = req(json!({"bodies": ["B"], "split_height": false}));
        let p = plan(&beam(100.0, 100.0, 600.0), &DEFAULT_PROFILE, &r).expect("plan");
        assert!(p.too_tall);
        assert_eq!(p.pieces(), 1);
    }

    #[test]
    fn too_many_pieces() {
        let r = req(json!({"bodies": ["B"]}));
        assert!(plan(&beam(2000.0, 2000.0, 10.0), &DEFAULT_PROFILE, &r).is_err());
    }

    #[test]
    fn hole_size_and_depth() {
        let r = req(json!({"bodies": ["B"]}));
        let b = beam(300.0, 50.0, 20.0);
        let p = plan(&b, &DEFAULT_PROFILE, &r).expect("plan");
        assert_eq!(
            hole(&r, &DEFAULT_PROFILE, DEFAULT_CLEARANCE, &p, &b),
            Some((2.05, 8.0))
        );
        let r =
            req(json!({"bodies": ["B"], "dowels": "pins", "pin_diameter": 4, "dowel_depth": 50}));
        // pieces 150 long: depth at most (150 - 2) / 2 = 74, so 50 stays
        assert_eq!(hole(&r, &DEFAULT_PROFILE, 0.2, &p, &b), Some((4.2, 50.0)));
        let r = req(json!({"bodies": ["B"], "dowels": "none"}));
        assert_eq!(hole(&r, &DEFAULT_PROFILE, 0.3, &p, &b), None);
    }

    #[test]
    fn no_hole_without_a_cut() {
        let r = req(json!({"bodies": ["B"]}));
        let b = beam(100.0, 50.0, 20.0);
        let p = plan(&b, &DEFAULT_PROFILE, &r).expect("plan");
        assert_eq!(hole(&r, &DEFAULT_PROFILE, 0.3, &p, &b), None);
        assert_eq!(no_dowels(&r, &p, None, true), None);
    }

    #[test]
    fn why_no_dowels() {
        let r = req(json!({"bodies": ["B"]}));
        let p = Plan {
            planes: [vec![1.0], vec![], vec![]],
            turned: false,
            too_tall: false,
        };
        // two pieces 2.5 mm long: depth (2.5 - 2) / 2 < 1
        let b = beam(5.0, 50.0, 20.0);
        let h = hole(&r, &DEFAULT_PROFILE, 0.3, &p, &b);
        assert_eq!(h, None);
        assert_eq!(
            no_dowels(&r, &p, h, true),
            Some("pieces too short for dowel holes")
        );
        assert_eq!(
            no_dowels(&r, &p, Some((2.05, 8.0)), false),
            Some("not a closed solid: no dowel holes")
        );
        assert_eq!(no_dowels(&r, &p, Some((2.05, 8.0)), true), None);
        let none = req(json!({"bodies": ["B"], "dowels": "none"}));
        assert_eq!(no_dowels(&none, &p, None, true), None);
        let m = json!({"bodies": [{"name": "Sheet", "closed": false}, {"name": "Solid"}]});
        assert!(!closed(&m, "Sheet"));
        assert!(closed(&m, "Solid"));
    }

    #[test]
    fn cells_of_a_grid() {
        let b = beam(300.0, 300.0, 20.0);
        let p = Plan {
            planes: [vec![150.0], vec![100.0, 200.0], vec![]],
            turned: false,
            too_tall: false,
        };
        assert_eq!(keep(8.0), 9.5);
        let c = cells(&b, &p, 0, keep(8.0));
        assert_eq!(c.len(), 3);
        assert_eq!(c[0], ([0.0, 0.0], [90.5, 20.0]));
        assert_eq!(c[1], ([109.5, 0.0], [190.5, 20.0]));
        let c = cells(&b, &p, 1, keep(8.0));
        assert_eq!(
            c,
            vec![([0.0, 0.0], [140.5, 20.0]), ([159.5, 0.0], [300.0, 20.0])]
        );
    }

    #[test]
    fn candidates_and_choice() {
        let c = candidates(0, 150.0, ([0.0, 0.0], [50.0, 20.0]), 2.05, 8.0, GRIDS[0]);
        assert_eq!(c.len(), 25);
        assert_eq!(c[0].probes.len(), 29);
        // the end caps: a wall beyond each end, on the hole's axis
        assert_eq!(c[0].probes[0], [140.5, 2.525, 2.525]);
        assert_eq!(c[0].probes[1], [159.5, 2.525, 2.525]);
        // reach 1.025 + 1.5 = 2.525
        assert_eq!(c[0].center, [150.0, 2.525, 2.525]);
        assert_eq!(c[24].center, [150.0, 47.475, 17.475]);
        let mut ok = vec![true; 25 * 29];
        // the first candidate fails one probe
        ok[3] = false;
        let chosen = choose(&c, &ok);
        assert_eq!(chosen, vec![[150.0, 2.525, 17.475], [150.0, 47.475, 2.525]]);
        assert_eq!(choose(&c, &vec![false; 25 * 29]), Vec::<[f64; 3]>::new());
        // 725 points
        assert_eq!(classify_calls("B", &c).len(), 3);
        assert_eq!(
            candidates(0, 150.0, ([0.0, 0.0], [50.0, 20.0]), 2.05, 8.0, GRIDS[2]).len(),
            289
        );
    }

    #[test]
    fn narrow_cells() {
        assert!(candidates(0, 1.0, ([0.0, 0.0], [4.0, 20.0]), 2.05, 8.0, 5).is_empty());
        let c = candidates(0, 1.0, ([0.0, 0.0], [5.5, 20.0]), 2.05, 8.0, 5);
        assert_eq!(c.len(), 5);
        assert_eq!(c[0].center[1], 2.75);
    }

    #[test]
    fn calls_and_replies() {
        let d = drill_call("Beam", 0, [150.0, 25.0, 10.0], 2.05, 8.0);
        assert_eq!(d["base"], json!([142.0, 25.0, 10.0]));
        assert_eq!(d["axis"], json!([1.0, 0.0, 0.0]));
        assert_eq!(d["height"], json!(16.0));
        let s = split_call("Beam", 2, 200.0);
        assert_eq!(
            s["plane"],
            json!({"origin": [0.0, 0.0, 200.0], "normal": [0.0, 0.0, 1.0]})
        );
        let m = json!({"bodies": [
            {"name": "Beam", "bbox": {"min": [150, 0, 0], "max": [300, 50, 20]}},
            {"name": "Beam (1)", "bbox": {"min": [0, 0, 0], "max": [150, 50, 20]}},
            {"name": "Odd", "bbox": {"min": [0, 0], "max": [1, 1, 1]}}
        ]});
        let boxes = bboxes(&m);
        assert_eq!(boxes.len(), 2);
        let pieces = vec!["Beam".to_string(), "Beam (1)".to_string()];
        assert_eq!(
            crossed(&pieces, &boxes, 0, 75.0),
            vec!["Beam (1)".to_string()]
        );
        assert!(crossed(&pieces, &boxes, 0, 150.0).is_empty());
        assert_eq!(
            created(&json!({"created_bodies": ["Beam (1)"]})),
            vec!["Beam (1)".to_string()]
        );
        assert_eq!(
            inside(&json!({"results": [{"class": "inside"}, {"class": "on"}]})),
            vec![true, false]
        );
        let r = req(json!({"bodies": ["Beam"]}));
        let p = Plan {
            planes: [vec![150.0], vec![], vec![]],
            turned: true,
            too_tall: false,
        };
        let reply = body_reply(
            "Beam",
            &p,
            &pieces,
            &boxes,
            2,
            0,
            Some((2.05, 8.0)),
            &r,
            None,
        );
        assert_eq!(reply["pieces"], json!(2));
        let short = body_reply(
            "Beam",
            &p,
            &pieces,
            &boxes,
            0,
            0,
            None,
            &r,
            Some("pieces too short for dowel holes"),
        );
        assert_eq!(
            short["notes"],
            json!([
                "turn the pieces 90° on the build plate",
                "pieces too short for dowel holes"
            ])
        );
        assert_eq!(
            reply["parts"][1],
            json!({"name": "Beam (1)", "size": [150.0, 50.0, 20.0]})
        );
        assert_eq!(
            reply["notes"],
            json!([
                "turn the pieces 90° on the build plate",
                "cut 2 filament piece(s) 15 mm long; holes Ø 2.05 mm"
            ])
        );
    }
}
