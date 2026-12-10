//! Lightweight pattern: cuts a grid of cells (hexagons, diamonds, circles or Voronoi cells)
//! into a flat face to save material and print time, laid out for FDM. Pure and testable
//! without the host.
//!
//! The cells are SolidCraft's own Cell Grid feature, so the pattern stays editable. The plugin
//! adds what Cell Grid does not know:
//! - the face is picked, the sketch is made on it and its outline projected (holes in the face
//!   become keep-outs, with the same rim);
//! - the web between cells is a whole number of extrusion lines and the rim around the edge is
//!   kept free;
//! - on walls (faces that are not level when printed) the grid turns so that no cell has a flat
//!   top: hexagons stand on a point and diamonds have 45° sides;
//! - by default the cells go through the wall at the picked point, as thick as the wall is
//!   there, not through the whole body, so the far wall of a box stays closed;
//! - the reply gives the material saved.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, t, tf};

const SIZE: (f64, f64) = (2.0, 100.0);
const LINE_WIDTH: (f64, f64) = (0.2, 1.2);
const LINES: (f64, f64) = (1.0, 10.0);
const RIM: (f64, f64) = (0.0, 50.0);
const DEPTH: (f64, f64) = (0.0, 100.0);
/// Cell Grid's limit of cells per feature (`MAX_CUT_CELLS` in SolidCraft).
pub const MAX_CELLS: f64 = 1000.0;
/// A face counts as level (top or bottom when printed) above this cosine to the print's up.
const LEVEL: f64 = 0.9;
/// The wall's thickness is probed at this spacing along the normal, in mm.
pub const PROBE_STEP: f64 = 0.1;
/// `inspect.classify_points` takes at most this many points.
pub const PROBE_POINTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Hexagon,
    Diamond,
    Circle,
    Voronoi,
}

impl Shape {
    fn code(self) -> &'static str {
        match self {
            Shape::Hexagon => "hexagon",
            Shape::Diamond => "diamond",
            Shape::Circle => "circle",
            Shape::Voronoi => "voronoi",
        }
    }

    /// Cell Grid's shape.
    fn grid_shape(self) -> &'static str {
        match self {
            Shape::Diamond => "square",
            s => s.code(),
        }
    }

    /// The area one cell and its share of web take: hexagonal layouts (hexagons, circles on
    /// the hexagonal dot grid, Voronoi cells round its centres) √3/2·p², square ones p².
    fn area_per_cell(self, pitch: f64) -> f64 {
        match self {
            Shape::Diamond => pitch * pitch,
            _ => 3f64.sqrt() / 2.0 * pitch * pitch,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub body: String,
    pub index: u64,
    pub point: [f64; 3],
    pub shape: Shape,
    pub size: f64,
    pub line_width: f64,
    pub lines: u32,
    pub rim: f64,
    /// 0: through the wall at the picked point; else a pocket this deep.
    pub depth: f64,
}

impl Request {
    pub fn web(&self) -> f64 {
        round(self.line_width * f64::from(self.lines))
    }
}

/// How the face lies when printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lie {
    Top,
    Bottom,
    Wall,
}

impl Lie {
    pub fn code(self) -> &'static str {
        match self {
            Lie::Top => "top",
            Lie::Bottom => "bottom",
            Lie::Wall => "wall",
        }
    }
}

fn round(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r == 0.0 { 0.0 } else { r }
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
    let pick = params
        .get("face")
        .and_then(|f| match f {
            Value::Array(a) if a.len() == 1 => a.first(),
            Value::Object(_) => Some(f),
            _ => None,
        })
        .ok_or_else(|| field("face", "pick one point on a flat face"))?;
    if pick.get("type").and_then(Value::as_str) != Some("face") {
        return Err(field("face", "pick faces only"));
    }
    let body = pick
        .get("body")
        .and_then(Value::as_str)
        .filter(|b| !b.is_empty())
        .ok_or_else(|| field("face", "pick one point on a flat face"))?;
    let index = pick
        .get("index")
        .and_then(Value::as_u64)
        .ok_or_else(|| field("face", "pick one point on a flat face"))?;
    let point = crate::bottom::vec3(pick.get("point"))
        .ok_or_else(|| field("face", "pick one point on a flat face"))?;
    let shape = match params.get("shape") {
        None | Some(Value::Null) => Shape::Hexagon,
        Some(v) => match v.as_str() {
            Some("hexagon") => Shape::Hexagon,
            Some("diamond") => Shape::Diamond,
            Some("circle") => Shape::Circle,
            Some("voronoi") => Shape::Voronoi,
            _ => {
                return Err(field(
                    "shape",
                    "must be `hexagon`, `diamond`, `circle` or `voronoi`",
                ));
            }
        },
    };
    let size = number(params, "size", 8.0, SIZE)?;
    let line_width = number(params, "line_width", 0.45, LINE_WIDTH)?;
    let lines = number(params, "lines", 2.0, LINES)?;
    if lines.fract() != 0.0 {
        return Err(field("lines", "must be a whole number"));
    }
    let rim = number(params, "rim", 3.0, RIM)?;
    let depth = number(params, "depth", 0.0, DEPTH)?;
    Ok(Request {
        body: body.to_string(),
        index,
        point,
        shape,
        size,
        line_width,
        // within 1..=10, checked above
        lines: lines as u32,
        rim,
        depth,
    })
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: [f64; 3]) -> Option<[f64; 3]> {
    let len = dot(a, a).sqrt();
    (len.is_finite() && len > 1e-9).then(|| [a[0] / len, a[1] / len, a[2] / len])
}

/// Face `index` of a `model.faces` reply: its outward normal (when flat), centroid and area.
pub fn face(faces: &Value, index: u64) -> Option<([f64; 3], [f64; 3], f64)> {
    let f = faces
        .get("faces")?
        .as_array()?
        .iter()
        .find(|f| f.get("index").and_then(Value::as_u64) == Some(index))?;
    let n = unit(crate::bottom::vec3(f.get("plane_normal"))?)?;
    let c = crate::bottom::vec3(f.get("centroid"))?;
    let area = f.get("area").and_then(Value::as_f64)?;
    Some((n, c, area))
}

pub fn lie(n: [f64; 3], up: [f64; 3]) -> Lie {
    let c = dot(n, up);
    if c > LEVEL {
        Lie::Top
    } else if c < -LEVEL {
        Lie::Bottom
    } else {
        Lie::Wall
    }
}

/// The sketch's x and y directions (x × y = n). On a wall y is the print's up as seen in the
/// face, so the grid can be turned to have no flat tops; on level faces x follows world X.
pub fn frame(n: [f64; 3], up: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    if lie(n, up) != Lie::Wall {
        return crate::label::frame(n);
    }
    let k = dot(up, n);
    let y = unit([up[0] - k * n[0], up[1] - k * n[1], up[2] - k * n[2]])?;
    Some((cross(y, n), y))
}

/// The grid's turn in degrees. Cell Grid's hexagons have flat sides along the sketch's x at 0°;
/// 30° stands them on a point along y (up on a wall). Squares turned 45° are diamonds.
pub fn angle(shape: Shape, lie: Lie) -> f64 {
    match (shape, lie) {
        (Shape::Hexagon, Lie::Wall) => 30.0,
        (Shape::Diamond, _) => 45.0,
        _ => 0.0,
    }
}

/// About how many cells fit on a face of `area` (an upper bound: the rim is not taken off).
pub fn estimate(r: &Request, area: f64) -> f64 {
    area / r.shape.area_per_cell(r.size + r.web())
}

/// The smallest cell size, in steps of 0.5 mm, that keeps the estimate within Cell Grid's limit.
pub fn min_size(r: &Request, area: f64) -> f64 {
    let pitch = (area / (MAX_CELLS * r.shape.area_per_cell(1.0))).sqrt();
    ((pitch - r.web()) * 2.0).ceil().max(SIZE.0 * 2.0) / 2.0
}

pub fn check(r: &Request, area: f64) -> Result<(), PlanError> {
    if estimate(r, area) > MAX_CELLS {
        return Err(field(
            "size",
            tf(
                "too small for this face: about {0} cells, at most {1}. Use at least {2} mm.",
                &[
                    &estimate(r, area).round(),
                    &MAX_CELLS,
                    &decimal(min_size(r, area), 1),
                ],
            ),
        ));
    }
    Ok(())
}

/// Points along the inward normal from the picked point, every [`PROBE_STEP`] from half a step
/// in, to find how thick the wall is there.
pub fn probe(r: &Request, n: [f64; 3]) -> Value {
    let points: Vec<[f64; 3]> = (0..PROBE_POINTS)
        .map(|k| {
            let d = PROBE_STEP * (k as f64 + 0.5);
            [
                round(r.point[0] - d * n[0]),
                round(r.point[1] - d * n[1]),
                round(r.point[2] - d * n[2]),
            ]
        })
        .collect();
    json!({ "body": r.body, "points": points })
}

/// The cut depth from the probe's reply: the first point outside the body, so the cut goes
/// just past the far side of the wall (at most a probe step). `None`: the body is thicker than
/// the probe reaches, so the cut goes through all of it.
pub fn wall_depth(reply: &Value) -> Result<Option<f64>, PlanError> {
    let results = reply
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| field("face", "pick one point on a flat face"))?;
    let first_out = results
        .iter()
        .position(|r| r.get("class").and_then(Value::as_str) != Some("inside"));
    match first_out {
        Some(0) => Err(field(
            "face",
            "pick a point on the face's material, away from holes and edges",
        )),
        Some(k) => Ok(Some(round(PROBE_STEP * (k as f64 + 0.5)))),
        None => Ok(None),
    }
}

pub fn sketch_call(centre: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Value {
    json!({
        "plane": {
            "origin": centre.map(round),
            "x_dir": x.map(round),
            "y_dir": y.map(round),
        },
        "name": "Lightweight pattern",
    })
}

pub fn project_call(r: &Request) -> Value {
    json!({ "refs": [{ "face": r.point, "body": r.body }] })
}

/// The Cell Grid call. `depth`: `None` through the whole body, else this deep.
pub fn grid_call(r: &Request, sketch: &Value, lie: Lie, depth: Option<f64>) -> Value {
    let mut call = json!({
        "sketch": sketch,
        "shape": r.shape.grid_shape(),
        "size": r.size,
        "web": r.web(),
        "angle": format!("{} deg", angle(r.shape, lie)),
        "clip": "whole",
        "margin": r.rim,
        "direction": "negative",
        "targets": [r.body],
        "name": "Lightweight pattern",
    });
    match depth {
        Some(d) => call["depth"] = json!(d),
        None => call["through_all"] = json!(true),
    }
    call
}

/// The cut's depth: the pocket asked for, else the wall's.
pub fn cut_depth(r: &Request, wall: Option<f64>) -> Option<f64> {
    if r.depth > 0.0 { Some(r.depth) } else { wall }
}

/// The volume of `body` in an `inspect.measure` reply.
pub fn volume(measure: &Value, body: &str) -> Option<f64> {
    measure
        .get("bodies")?
        .as_array()?
        .iter()
        .find(|b| b.get("name").and_then(Value::as_str) == Some(body))?
        .get("volume_mm3")?
        .as_f64()
}

pub fn notes(r: &Request, lie: Lie) -> Vec<String> {
    let mut notes = Vec::new();
    if lie == Lie::Wall && r.shape == Shape::Circle && r.size > 6.0 {
        notes.push(t(
            "On a wall the top of each circle overhangs; hexagons or diamonds print cleaner.",
        ));
    }
    if lie == Lie::Wall && r.shape == Shape::Voronoi {
        notes.push(t(
            "On a wall some Voronoi cells have flat tops that must bridge.",
        ));
    }
    if lie == Lie::Bottom && r.depth > 0.0 {
        notes.push(tf(
            "The pockets open downwards: their ceilings bridge up to {0} mm.",
            &[&decimal(r.size * 2.0 / 3f64.sqrt(), 1)],
        ));
    }
    if r.lines == 1 {
        notes.push(t("Webs one line wide are fragile; two lines are stronger."));
    }
    notes
}

#[allow(clippy::too_many_arguments)]
pub fn reply(
    r: &Request,
    lie: Lie,
    depth: Option<f64>,
    before: Option<f64>,
    after: Option<f64>,
    density: f64,
) -> Value {
    let removed = match (before, after) {
        (Some(b), Some(a)) => Some(b - a),
        _ => None,
    };
    let percent = match (removed, before) {
        (Some(d), Some(b)) if b > 0.0 => Some((d / b * 1000.0).round() / 10.0),
        _ => None,
    };
    json!({
        "body": r.body,
        "shape": r.shape.code(),
        "size": r.size,
        "web": r.web(),
        "rim": r.rim,
        "face": lie.code(),
        "angle": angle(r.shape, lie),
        "depth": match depth { Some(d) => json!(d), None => json!("through") },
        "removed_mm3": removed.map(|d| (d * 10.0).round() / 10.0),
        "removed_percent": percent,
        "saved_g": removed.map(|d| (d * density / 100.0).round() / 10.0),
        "notes": notes(r, lie),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick() -> Value {
        json!({"face": [{"type": "face", "body": "Wall", "index": 1, "point": [30, 0, 20]}]})
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(p, q)| (p - q).abs() < 1e-9)
    }

    #[test]
    fn requests() {
        let r = request(&pick()).expect("request");
        assert_eq!(
            (r.body.as_str(), r.index, r.shape),
            ("Wall", 1, Shape::Hexagon)
        );
        assert_eq!((r.size, r.web(), r.rim, r.depth), (8.0, 0.9, 3.0, 0.0));
        let mut p = pick();
        p["shape"] = json!("diamond");
        p["lines"] = json!(3);
        p["line_width"] = json!(0.4);
        let r = request(&p).expect("request");
        assert_eq!((r.shape, r.web()), (Shape::Diamond, 1.2));
        for (k, v) in [
            ("shape", json!("star")),
            ("size", json!(1)),
            ("lines", json!(1.5)),
            ("lines", json!(0)),
            ("line_width", json!(2)),
            ("rim", json!(-1)),
            ("depth", json!("x")),
        ] {
            let mut p = pick();
            p[k] = v.clone();
            assert!(request(&p).is_err(), "{k} {v}");
        }
        assert!(request(&json!({"face": []})).is_err());
    }

    #[test]
    fn walls_stand_cells_on_a_point() {
        let up = [0.0, 0.0, 1.0];
        // front wall of a box: x along +X, y up
        let n = [0.0, -1.0, 0.0];
        assert_eq!(lie(n, up), Lie::Wall);
        let (x, y) = frame(n, up).expect("frame");
        assert!(close(x, [1.0, 0.0, 0.0]) && close(y, [0.0, 0.0, 1.0]));
        assert!(close(cross(x, y), n));
        assert_eq!(angle(Shape::Hexagon, Lie::Wall), 30.0);
        assert_eq!(angle(Shape::Hexagon, Lie::Top), 0.0);
        assert_eq!(angle(Shape::Diamond, Lie::Top), 45.0);
        // a sloped face: y follows the slope upwards
        let s = 0.5f64.sqrt();
        let n = [0.0, -s, s];
        let (x, y) = frame(n, up).expect("frame");
        assert!(close(y, [0.0, s, s]) && close(cross(x, y), n));
        // top and bottom of a plate
        assert_eq!(lie([0.0, 0.0, 1.0], up), Lie::Top);
        assert_eq!(lie([0.0, 0.0, -1.0], up), Lie::Bottom);
        // a body printed on its side: its +Y face is the top
        assert_eq!(lie([0.0, 1.0, 0.0], [0.0, 1.0, 0.0]), Lie::Top);
    }

    #[test]
    fn estimates_cells_and_the_smallest_size() {
        let r = request(&pick()).expect("request");
        // 60 × 40 face, pitch 8.9: 2400 / (√3/2 · 79.21) = 34.99
        let e = estimate(&r, 2400.0);
        assert!((e - 2400.0 / (3f64.sqrt() / 2.0 * 79.21)).abs() < 1e-9);
        assert!(check(&r, 2400.0).is_ok());
        // a 1 m² face needs bigger cells: pitch √(1e6 / (1000 · √3/2)) = 33.98, size 33.08 → 33.5
        let big = 1.0e6;
        assert_eq!(min_size(&r, big), 33.5);
        assert!(check(&r, big).is_err());
        let mut r2 = r.clone();
        r2.size = min_size(&r, big);
        assert!(estimate(&r2, big) <= MAX_CELLS);
    }

    #[test]
    fn finds_the_walls_thickness() {
        let r = request(&pick()).expect("request");
        let p = probe(&r, [0.0, -1.0, 0.0]);
        let points = p["points"].as_array().expect("points");
        assert_eq!(points.len(), PROBE_POINTS);
        assert_eq!(points[0], json!([30.0, 0.05, 20.0]));
        let classes = |inside: usize| {
            json!({"results": (0..PROBE_POINTS)
                .map(|k| json!({"class": if k < inside { "inside" } else { "outside" }}))
                .collect::<Vec<_>>()})
        };
        // 3 mm wall: points at 0.05 … 2.95 inside, 3.05 outside
        assert_eq!(wall_depth(&classes(30)).expect("depth"), Some(3.05));
        assert_eq!(wall_depth(&classes(PROBE_POINTS)).expect("depth"), None);
        assert!(wall_depth(&classes(0)).is_err());
        assert!(wall_depth(&json!({})).is_err());
    }

    #[test]
    fn grid_call_and_reply() {
        let r = request(&pick()).expect("request");
        let call = grid_call(&r, &json!(3), Lie::Wall, Some(3.05));
        assert_eq!(call["shape"], "hexagon");
        assert_eq!(call["angle"], "30 deg");
        assert_eq!(
            (call["web"].as_f64(), call["margin"].as_f64()),
            (Some(0.9), Some(3.0))
        );
        assert_eq!(call["depth"], 3.05);
        assert!(call.get("through_all").is_none());
        let through = grid_call(&r, &json!(3), Lie::Top, None);
        assert_eq!(
            (through["through_all"].clone(), through["angle"].clone()),
            (json!(true), json!("0 deg"))
        );
        assert_eq!(cut_depth(&r, Some(3.05)), Some(3.05));
        let mut pocket = r.clone();
        pocket.depth = 1.0;
        assert_eq!(cut_depth(&pocket, None), Some(1.0));
        let reply = reply(&r, Lie::Wall, Some(3.05), Some(7200.0), Some(5040.0), 1.24);
        assert_eq!(reply["removed_mm3"], 2160.0);
        assert_eq!(reply["removed_percent"], 30.0);
        // 2160 mm³ · 1.24 g/cm³ = 2.6784 g
        assert_eq!(reply["saved_g"], 2.7);
        assert_eq!(reply["face"], "wall");
    }

    #[test]
    fn sketch_on_the_face() {
        let r = request(&pick()).expect("request");
        let s = sketch_call([30.0, 0.0, 20.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert_eq!(s["plane"]["origin"], json!([30.0, 0.0, 20.0]));
        assert_eq!(s["plane"]["y_dir"], json!([0.0, 0.0, 1.0]));
        let p = project_call(&r);
        assert_eq!(p["refs"][0]["body"], "Wall");
        assert_eq!(p["refs"][0]["face"], json!([30.0, 0.0, 20.0]));
    }

    #[test]
    fn notes_warn_about_overhangs_and_thin_webs() {
        let mut r = request(&pick()).expect("request");
        assert!(notes(&r, Lie::Wall).is_empty());
        r.shape = Shape::Circle;
        assert_eq!(notes(&r, Lie::Wall).len(), 1);
        assert!(notes(&r, Lie::Top).is_empty());
        r.shape = Shape::Voronoi;
        r.lines = 1;
        assert_eq!(notes(&r, Lie::Wall).len(), 2);
        r.depth = 1.0;
        assert_eq!(notes(&r, Lie::Bottom).len(), 2);
    }

    #[test]
    fn reads_faces_and_volumes() {
        let faces = json!({"faces": [{"index": 1, "plane_normal": [0, -2, 0], "centroid": [30, 0, 20], "area": 2400.0}]});
        let (n, c, a) = face(&faces, 1).expect("face");
        assert!(close(n, [0.0, -1.0, 0.0]) && close(c, [30.0, 0.0, 20.0]) && a == 2400.0);
        assert!(face(&faces, 2).is_none());
        let m = json!({"bodies": [{"name": "Wall", "volume_mm3": 7200.0}]});
        assert_eq!(volume(&m, "Wall"), Some(7200.0));
        assert_eq!(volume(&m, "Other"), None);
    }
}
