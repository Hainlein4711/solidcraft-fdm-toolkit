//! Knurl: straight grip grooves around a round outer face, as exact geometry. Pure and testable
//! without the host.
//!
//! One groove is a cylinder parallel to the face's axis, as long as the face, cut into the
//! body; SolidCraft's circular pattern copies it around the axis. The groove's radius is the
//! depth, or more for a wide pitch, and its centre lies `radius - depth` outside the face, so it
//! sinks exactly `depth` deep. The count is the circumference over the pitch, rounded.
//! Straight grooves print cleanly standing up; a diamond knurl would need helical cuts.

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

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub body: String,
    pub index: u64,
    pub point: [f64; 3],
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
    Ok(Request {
        body: body.to_string(),
        index,
        point,
        pitch: number(params, "pitch", 1.5, PITCH)?,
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

pub fn plan(r: &Request, round: &Round, (lo, hi): (f64, f64)) -> Result<Knurl, PlanError> {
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
    let pitch = 2.0 * PI * round.radius / count as f64;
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
    json!({
        "features": [groove_feature],
        "axis": { "origin": k.axis_origin, "dir": k.axis },
        "count": k.count,
        "name": "Knurl",
    })
}

pub fn reply(r: &Request, k: &Knurl) -> Value {
    json!({
        "body": r.body,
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
