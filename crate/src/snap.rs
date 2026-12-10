//! Snap-fit pair: a cantilever snap arm on one part and the matching window in the other, with
//! the clearance from the tolerance calibration, and a strain check. Pure and testable without
//! the host.
//!
//! Two faces are picked: the face the arm stands on (part A, the arm points out of it) and the
//! face of part B's wall that the catch hooks into (it faces the arm). The arm is SolidCraft's
//! own Snap Fit feature: in its frame x points into the wall (the hook), y up the arm. Its side
//! facing the wall lies `clearance` in front of the wall; the catch stands `catch_depth` out at
//! the tip, its flat ledge `catch_length` below the tip, facing back towards A. The window is cut
//! through B's wall where the catch sits, `clearance` larger on every side, so the ledge holds on
//! the window's edge nearest to A.
//!
//! Both faces must lie along the world axes (the window is a box) and stand at right angles.
//!
//! The strain at the arm's root when the catch is pushed in, for an arm of constant section, is
//! ε = 1.5 · t · y / L² (t thickness, y = catch depth, L length). Above the allowed strain the
//! reply says so and names the shortest arm that keeps within it.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, t, tf};

const LENGTH: (f64, f64) = (3.0, 100.0);
const THICKNESS: (f64, f64) = (0.4, 10.0);
const WIDTH: (f64, f64) = (1.0, 50.0);
const CATCH_DEPTH: (f64, f64) = (0.2, 5.0);
const CATCH_LENGTH: (f64, f64) = (0.5, 20.0);
const CLEARANCE: (f64, f64) = (0.05, 1.0);
const STRAIN: (f64, f64) = (0.5, 10.0);
pub const DEFAULT_CLEARANCE: f64 = 0.3;
/// Normals count as along an axis, or at right angles, within this cosine.
const AXIS: f64 = 0.9999;
const SQUARE: f64 = 1e-4;
/// An arm this close to the print's up bends across the layers.
const UPRIGHT: f64 = 0.7;

#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub body: String,
    pub index: u64,
    pub point: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub arm: Pick,
    pub wall: Pick,
    pub length: f64,
    pub thickness: f64,
    pub width: f64,
    pub catch_depth: f64,
    pub catch_length: f64,
    /// 0: the saved clearance, else the default.
    pub clearance: f64,
    /// Per cent.
    pub max_strain: f64,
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

fn pick(params: &Value, key: &'static str) -> Result<Pick, PlanError> {
    let p = params
        .get(key)
        .and_then(|f| match f {
            Value::Array(a) if a.len() == 1 => a.first(),
            Value::Object(_) => Some(f),
            _ => None,
        })
        .ok_or_else(|| field(key, "pick one point on a flat face"))?;
    if p.get("type").and_then(Value::as_str) != Some("face") {
        return Err(field(key, "pick faces only"));
    }
    let body = p
        .get("body")
        .and_then(Value::as_str)
        .filter(|b| !b.is_empty())
        .ok_or_else(|| field(key, "pick one point on a flat face"))?;
    let index = p
        .get("index")
        .and_then(Value::as_u64)
        .ok_or_else(|| field(key, "pick one point on a flat face"))?;
    let point = crate::bottom::vec3(p.get("point"))
        .ok_or_else(|| field(key, "pick one point on a flat face"))?;
    Ok(Pick {
        body: body.to_string(),
        index,
        point,
    })
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let arm = pick(params, "arm_face")?;
    let wall = pick(params, "wall_face")?;
    if arm.body == wall.body {
        return Err(field(
            "wall_face",
            "pick a face of the other part: arm and window belong to two bodies",
        ));
    }
    let length = number(params, "length", 12.0, LENGTH)?;
    let catch_length = number(params, "catch_length", 2.0, CATCH_LENGTH)?;
    if catch_length >= length {
        return Err(field("catch_length", "must be shorter than the arm"));
    }
    let clearance = match params.get("clearance") {
        Some(v) if v.as_f64() == Some(0.0) => 0.0,
        _ => number(params, "clearance", 0.0, CLEARANCE)?,
    };
    Ok(Request {
        arm,
        wall,
        length,
        thickness: number(params, "thickness", 1.6, THICKNESS)?,
        width: number(params, "width", 6.0, WIDTH)?,
        catch_depth: number(params, "catch_depth", 1.0, CATCH_DEPTH)?,
        catch_length,
        clearance,
        max_strain: number(params, "max_strain", 2.0, STRAIN)?,
    })
}

/// The clearance used and where it came from.
pub fn clearance(r: &Request, saved: Option<f64>) -> (f64, &'static str) {
    if r.clearance > 0.0 {
        (r.clearance, "typed")
    } else if let Some(s) = saved.filter(|s| s.is_finite() && *s > 0.0) {
        (s, "saved")
    } else {
        (DEFAULT_CLEARANCE, "default")
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]]
}

/// The world axis `n` lies along: index and sign.
fn axis(n: [f64; 3]) -> Option<(usize, f64)> {
    (0..3)
        .find(|&i| n[i].abs() >= AXIS)
        .map(|i| (i, n[i].signum()))
}

fn unit_axis(i: usize, sign: f64) -> [f64; 3] {
    let mut v = [0.0; 3];
    v[i] = sign;
    v
}

/// The plan, from the two faces' outward normals.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Up the arm: out of A's face.
    pub direction: [f64; 3],
    /// Into B's wall.
    pub hook: [f64; 3],
    /// The arm's root, on A's face, its catch side `clearance` in front of the wall.
    pub position: [f64; 3],
    pub clearance: f64,
}

pub fn plan(r: &Request, n_arm: [f64; 3], n_wall: [f64; 3], c: f64) -> Result<Plan, PlanError> {
    let (ia, sa) = axis(n_arm).ok_or_else(|| {
        field(
            "arm_face",
            "pick a face along the X, Y or Z axis: the window is cut as a box",
        )
    })?;
    let (iw, sw) = axis(n_wall).ok_or_else(|| {
        field(
            "wall_face",
            "pick a face along the X, Y or Z axis: the window is cut as a box",
        )
    })?;
    if dot(n_arm, n_wall).abs() > SQUARE || ia == iw {
        return Err(field(
            "wall_face",
            "pick a wall at right angles to the arm's face, facing the arm",
        ));
    }
    let direction = unit_axis(ia, sa);
    let hook = unit_axis(iw, -sw);
    // move the picked point across the face, along the hook, to `c` in front of the wall
    let shift = dot(r.wall.point, hook) - c - dot(r.arm.point, hook);
    let position = add(r.arm.point, hook, shift).map(round);
    Ok(Plan {
        direction,
        hook,
        position,
        clearance: c,
    })
}

pub fn arm_call(r: &Request, p: &Plan) -> Value {
    json!({
        "position": p.position,
        "direction": p.direction,
        "hook": p.hook,
        "length": r.length,
        "thickness": r.thickness,
        "width": r.width,
        "catch_depth": r.catch_depth,
        "catch_length": r.catch_length,
        "body": r.arm.body,
    })
}

/// Points into B's wall along the hook from the face, every probe step, at the catch's height.
pub fn probe(r: &Request, p: &Plan) -> Value {
    let mid = r.length - r.catch_length / 2.0;
    let start = add(add(p.position, p.direction, mid), p.hook, p.clearance);
    let points: Vec<[f64; 3]> = (0..crate::pattern::PROBE_POINTS)
        .map(|k| add(start, p.hook, crate::pattern::PROBE_STEP * (k as f64 + 0.5)).map(round))
        .collect();
    json!({ "body": r.wall.body, "points": points })
}

/// The window through B's wall, `depth` deep from its face (through the wall), as a `solid.box`
/// cut. Its edge nearest A is `clearance` below the catch's ledge, the others `clearance` clear
/// of the catch.
pub fn window_call(r: &Request, p: &Plan, depth: f64) -> Value {
    let c = p.clearance;
    let face = dot(p.position, p.hook) + c;
    // ranges along hook, direction and across, in world coordinates of the arm's root
    let along_hook = (face, face + depth);
    let base = dot(p.position, p.direction);
    let up = (base + r.length - r.catch_length - c, base + r.length + c);
    let mut lo = [0.0; 3];
    let mut hi = [0.0; 3];
    for i in 0..3 {
        let (a, b) = if p.hook[i] != 0.0 {
            (along_hook.0 * p.hook[i], along_hook.1 * p.hook[i])
        } else if p.direction[i] != 0.0 {
            (up.0 * p.direction[i], up.1 * p.direction[i])
        } else {
            let m = p.position[i];
            let h = r.width / 2.0 + c;
            (m - h, m + h)
        };
        lo[i] = round(a.min(b));
        hi[i] = round(a.max(b));
    }
    json!({
        "length": round(hi[0] - lo[0]),
        "width": round(hi[1] - lo[1]),
        "height": round(hi[2] - lo[2]),
        "corner": lo,
        "operation": "cut",
        "targets": [r.wall.body],
    })
}

/// The window's depth from the probe: through the wall (just past it), or `catch_depth` plus
/// clearance when the wall is thicker than the probe reaches.
pub fn window_depth(r: &Request, p: &Plan, reply: &Value) -> Result<f64, PlanError> {
    match crate::pattern::wall_depth(reply) {
        Ok(Some(d)) => Ok(d),
        Ok(None) => Ok(round(r.catch_depth + 2.0 * p.clearance)),
        Err(_) => Err(field(
            "wall_face",
            "the catch would not reach into this wall: pick the wall's face that the arm runs along",
        )),
    }
}

/// Strain at the arm's root, in per cent.
pub fn strain(r: &Request) -> f64 {
    1.5 * r.thickness * r.catch_depth / (r.length * r.length) * 100.0
}

/// The shortest arm within the allowed strain, rounded up to 0.5 mm.
pub fn min_length(r: &Request) -> f64 {
    let l = (1.5 * r.thickness * r.catch_depth / (r.max_strain / 100.0)).sqrt();
    (l * 2.0).ceil() / 2.0
}

pub fn notes(r: &Request, p: &Plan, up: [f64; 3]) -> Vec<String> {
    let mut notes = Vec::new();
    if strain(r) > r.max_strain {
        notes.push(tf(
            "Strain {0} % is above the {1} % allowed: the arm may break. Make it at least {2} mm long, or thinner, or the catch shallower.",
            &[
                &decimal(strain(r), 2),
                &decimal(r.max_strain, 1),
                &decimal(min_length(r), 1),
            ],
        ));
    }
    if dot(p.direction, up).abs() > UPRIGHT {
        notes.push(t(
            "The arm stands upright when printed and bends across its layers, where it breaks easily. Print the part so the arm lies flat.",
        ));
    }
    notes
}

pub fn reply(r: &Request, p: &Plan, source: &str, depth: f64, up: [f64; 3]) -> Value {
    json!({
        "arm_body": r.arm.body,
        "window_body": r.wall.body,
        "position": p.position,
        "clearance": p.clearance,
        "clearance_from": source,
        "window_depth": depth,
        "strain_percent": (strain(r) * 100.0).round() / 100.0,
        "strain_ok": strain(r) <= r.max_strain,
        "notes": notes(r, p, up),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Value {
        json!({
            "arm_face": [{"type": "face", "body": "Lid", "index": 5, "point": [30, 15, 20]}],
            "wall_face": [{"type": "face", "body": "Tray", "index": 6, "point": [38, 15, 11]}],
        })
    }

    #[test]
    fn requests() {
        let r = request(&params()).expect("request");
        assert_eq!((r.arm.body.as_str(), r.wall.body.as_str()), ("Lid", "Tray"));
        assert_eq!(
            (
                r.length,
                r.thickness,
                r.width,
                r.catch_depth,
                r.catch_length
            ),
            (12.0, 1.6, 6.0, 1.0, 2.0)
        );
        assert_eq!((r.clearance, r.max_strain), (0.0, 2.0));
        for (k, v) in [
            ("length", json!(1)),
            ("catch_length", json!(12)),
            ("clearance", json!(2)),
            ("thickness", json!("x")),
        ] {
            let mut p = params();
            p[k] = v.clone();
            assert!(request(&p).is_err(), "{k} {v}");
        }
        let mut p = params();
        p["wall_face"][0]["body"] = json!("Lid");
        assert!(request(&p).is_err());
        assert!(request(&json!({"arm_face": []})).is_err());
    }

    #[test]
    fn clearance_typed_saved_or_default() {
        let mut r = request(&params()).expect("request");
        assert_eq!(clearance(&r, None), (0.3, "default"));
        assert_eq!(clearance(&r, Some(0.25)), (0.25, "saved"));
        r.clearance = 0.4;
        assert_eq!(clearance(&r, Some(0.25)), (0.4, "typed"));
    }

    #[test]
    fn plans_the_arm_in_front_of_the_wall() {
        let r = request(&params()).expect("request");
        // lid's underside faces down, the tray's +X wall faces in (-X)
        let p = plan(&r, [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], 0.3).expect("plan");
        assert_eq!(p.direction, [0.0, 0.0, -1.0]);
        assert_eq!(p.hook, [1.0, 0.0, 0.0]);
        assert_eq!(p.position, [37.7, 15.0, 20.0]);
        let a = arm_call(&r, &p);
        assert_eq!(a["hook"], json!([1.0, 0.0, 0.0]));
        assert_eq!(a["body"], "Lid");
        // not square, or not along an axis
        assert!(plan(&r, [0.0, 0.0, -1.0], [0.0, 0.0, 1.0], 0.3).is_err());
        let s = 0.5f64.sqrt();
        assert!(plan(&r, [0.0, 0.0, -1.0], [-s, -s, 0.0], 0.3).is_err());
    }

    #[test]
    fn window_holds_the_ledge() {
        let r = request(&params()).expect("request");
        let p = plan(&r, [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], 0.3).expect("plan");
        let w = window_call(&r, &p, 2.05);
        // x from the wall's face 38 through 2.05; z from the tip 8 - 0.3 to the ledge 10 + 0.3;
        // y across 15 ± (3 + 0.3)
        assert_eq!(w["corner"], json!([38.0, 11.7, 7.7]));
        assert_eq!(
            (
                w["length"].as_f64(),
                w["width"].as_f64(),
                w["height"].as_f64()
            ),
            (Some(2.05), Some(6.6), Some(2.6))
        );
        assert_eq!(w["targets"], json!(["Tray"]));
        let probe = probe(&r, &p);
        assert_eq!(probe["points"][0], json!([38.05, 15.0, 9.0]));
        let classes = |inside: usize| {
            json!({"results": (0..crate::pattern::PROBE_POINTS)
                .map(|k| json!({"class": if k < inside { "inside" } else { "outside" }}))
                .collect::<Vec<_>>()})
        };
        assert_eq!(window_depth(&r, &p, &classes(20)).expect("depth"), 2.05);
        assert_eq!(
            window_depth(&r, &p, &classes(crate::pattern::PROBE_POINTS)).expect("depth"),
            1.6
        );
        assert!(window_depth(&r, &p, &classes(0)).is_err());
    }

    #[test]
    fn checks_the_strain() {
        let mut r = request(&params()).expect("request");
        // 1.5 · 1.6 · 1 / 144 = 1.667 %
        assert!((strain(&r) - 1.5 * 1.6 / 144.0 * 100.0).abs() < 1e-12);
        let p = plan(&r, [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], 0.3).expect("plan");
        assert!(notes(&r, &p, [1.0, 0.0, 0.0]).is_empty());
        // upright arm
        assert_eq!(notes(&r, &p, [0.0, 0.0, 1.0]).len(), 1);
        r.length = 8.0;
        // 1.5 · 1.6 / 64 = 3.75 % > 2 %: at least √(2.4 / 0.02) = 10.95 → 11
        assert_eq!(min_length(&r), 11.0);
        let reply = reply(&r, &p, "default", 2.05, [1.0, 0.0, 0.0]);
        assert_eq!(reply["strain_percent"], 3.75);
        assert_eq!(reply["strain_ok"], false);
        assert_eq!(reply["notes"].as_array().map(Vec::len), Some(1));
    }
}
