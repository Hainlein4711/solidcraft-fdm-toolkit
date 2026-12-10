//! Living hinge: a U-shaped groove across a flat plate that leaves a thin web at the bottom, so
//! the plate folds along it. Pure and testable without the host.
//!
//! The groove is cut from the picked top face (pointing up, +Z) straight across the body along
//! X or Y, through the picked point. Its floor is a half cylinder whose lowest line is `web`
//! above the body's bottom, so the web is exactly that thick and has no sharp corner where it
//! meets the walls. The web lies on the plate, where layers are laid along the fold: printed
//! that way it bends instead of splitting between layers.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, tf};
use crate::split::Bbox;

const WIDTH: (f64, f64) = (1.0, 20.0);
const WEB: (f64, f64) = (0.2, 3.0);
/// Cuts reach this far past the body and above its top, in mm.
const OVERRUN: f64 = 1.0;
/// A face counts as pointing up above this cosine.
const UP: f64 = 0.999;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub body: String,
    pub index: u64,
    pub point: [f64; 3],
    /// 0: along X, 1: along Y.
    pub axis: usize,
    pub width: f64,
    pub web: f64,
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
        .filter(|p| p.get("type").and_then(Value::as_str) == Some("face"))
        .ok_or_else(|| field("face", "pick one point on the top face"))?;
    let body = pick
        .get("body")
        .and_then(Value::as_str)
        .filter(|b| !b.is_empty())
        .ok_or_else(|| field("face", "pick one point on the top face"))?;
    let index = pick
        .get("index")
        .and_then(Value::as_u64)
        .ok_or_else(|| field("face", "pick one point on the top face"))?;
    let point = crate::bottom::vec3(pick.get("point"))
        .ok_or_else(|| field("face", "pick one point on the top face"))?;
    let axis = match params.get("direction") {
        None | Some(Value::Null) => 1,
        Some(v) => match v.as_str() {
            Some("x") => 0,
            Some("y") => 1,
            _ => return Err(field("direction", "must be `x` or `y`")),
        },
    };
    Ok(Request {
        body: body.to_string(),
        index,
        point,
        axis,
        width: number(params, "width", 3.0, WIDTH)?,
        web: number(params, "web", 0.5, WEB)?,
    })
}

/// Whether face `index` of a `model.faces` reply is flat and points up.
pub fn points_up(faces: &Value, index: u64) -> bool {
    faces
        .get("faces")
        .and_then(Value::as_array)
        .and_then(|a| {
            a.iter()
                .find(|f| f.get("index").and_then(Value::as_u64) == Some(index))
        })
        .and_then(|f| crate::bottom::vec3(f.get("plane_normal")))
        .is_some_and(|n| {
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            len > 1e-9 && n[2] / len > UP
        })
}

fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// The groove: a box above the floor's axis and the half cylinder below it, both cutting only
/// the picked body.
pub fn cuts(r: &Request, b: &Bbox) -> Result<Vec<(&'static str, Value)>, PlanError> {
    let top = r.point[2];
    let radius = r.width / 2.0;
    let floor = b.min[2] + r.web;
    let axis_z = floor + radius;
    if axis_z > top {
        return Err(field(
            "width",
            tf(
                "too wide for this plate: at most {0} mm with this web",
                &[&decimal(2.0 * (top - floor), 2)],
            ),
        ));
    }
    let along = r.axis;
    let across = 1 - along;
    let start = b.min[along] - OVERRUN;
    let length = b.max[along] - b.min[along] + 2.0 * OVERRUN;
    let mut corner = [0.0; 3];
    corner[along] = start;
    corner[across] = r.point[across] - radius;
    corner[2] = axis_z;
    let mut size = [0.0; 3];
    size[along] = length;
    size[across] = r.width;
    size[2] = top - axis_z + OVERRUN;
    let mut base = [0.0; 3];
    base[along] = start;
    base[across] = r.point[across];
    base[2] = axis_z;
    let box_call = json!({
        "corner": corner.map(round),
        "length": round(size[0]),
        "width": round(size[1]),
        "height": round(size[2]),
        "operation": "cut",
        "targets": [r.body],
        "name": "Living hinge",
    });
    let cylinder = json!({
        "base": base.map(round),
        "axis": if along == 0 { "X" } else { "Y" },
        "radius": round(radius),
        "height": round(length),
        "operation": "cut",
        "targets": [r.body],
        "name": "Living hinge",
    });
    Ok(vec![("solid.box", box_call), ("solid.cylinder", cylinder)])
}

pub fn reply(r: &Request) -> Value {
    json!({
        "body": r.body,
        "direction": if r.axis == 0 { "x" } else { "y" },
        "width": r.width,
        "web": r.web,
        "next": crate::i18n::t("Print flat with the groove up, so the web lies on the plate. PP and PETG bend many times; PLA cracks after a few bends."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick() -> Value {
        json!({"face": [{"type": "face", "body": "Block", "index": 0, "point": [10, 10, 10]}]})
    }

    fn block() -> Bbox {
        Bbox {
            min: [0.0, 0.0, 0.0],
            max: [20.0, 20.0, 10.0],
        }
    }

    #[test]
    fn groove_along_y() {
        let r = request(&pick()).expect("request");
        assert_eq!((r.axis, r.width, r.web), (1, 3.0, 0.5));
        let c = cuts(&r, &block()).expect("cuts");
        assert_eq!(c[0].1["corner"], json!([8.5, -1.0, 2.0]));
        assert_eq!(
            (
                c[0].1["length"].clone(),
                c[0].1["width"].clone(),
                c[0].1["height"].clone()
            ),
            (json!(3.0), json!(22.0), json!(9.0))
        );
        assert_eq!(c[1].1["base"], json!([10.0, -1.0, 2.0]));
        assert_eq!(
            (c[1].1["axis"].clone(), c[1].1["radius"].clone()),
            (json!("Y"), json!(1.5))
        );
        assert_eq!(c[1].1["targets"], json!(["Block"]));
    }

    #[test]
    fn groove_along_x_and_limits() {
        let mut p = pick();
        p["direction"] = json!("x");
        p["width"] = json!(4);
        p["web"] = json!(1);
        let r = request(&p).expect("request");
        let c = cuts(&r, &block()).expect("cuts");
        assert_eq!(c[0].1["corner"], json!([-1.0, 8.0, 3.0]));
        assert_eq!(c[1].1["axis"], json!("X"));
        p["width"] = json!(20);
        let r = request(&p).expect("request");
        assert!(cuts(&r, &block()).is_err());
        for (k, v) in [
            ("direction", json!("z")),
            ("web", json!(0.1)),
            ("width", json!(30)),
        ] {
            let mut p = pick();
            p[k] = v;
            assert!(request(&p).is_err(), "{k}");
        }
        assert!(request(&json!({"face": []})).is_err());
    }

    #[test]
    fn only_faces_pointing_up() {
        let faces = json!({"faces": [
            {"index": 0, "plane_normal": [0, 0, 1]},
            {"index": 5, "plane_normal": [0, 0, -1]},
            {"index": 2, "plane_normal": [0.1, 0, 0.9]},
            {"index": 3}
        ]});
        assert!(points_up(&faces, 0));
        assert!(!points_up(&faces, 5) && !points_up(&faces, 2) && !points_up(&faces, 3));
        assert_eq!(
            reply(&request(&pick()).expect("request"))["direction"],
            json!("y")
        );
    }
}
