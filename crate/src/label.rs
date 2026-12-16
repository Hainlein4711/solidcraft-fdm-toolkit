//! Part label: text sunk into (or raised from) a flat face, centred on the point picked, so
//! printed parts can be told apart. Pure and testable without the host.
//!
//! The sketch lies in the face's plane, its origin at the picked point. Its x axis runs along
//! world X on faces that point up or down, else level along the face; its y axis completes the
//! frame so that the face's outward normal is x × y and the text reads from outside, also on the
//! bottom face. The text is SolidCraft's own sketch text, the relief its Emboss feature.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::tf;

const HEIGHT: (f64, f64) = (1.0, 50.0);
const DEPTH: (f64, f64) = (0.1, 5.0);
const MAX_TEXT: usize = 60;
/// Faces whose normal is this close to ±Z count as up or down (cosine).
const LEVEL: f64 = 0.9;

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub body: String,
    pub index: u64,
    pub point: [f64; 3],
    /// Empty: the body's name.
    pub text: String,
    pub height: f64,
    pub depth: f64,
    pub raised: bool,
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

fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
    crate::bottom::vec3(v)
}

pub fn request(params: &Value) -> Result<Label, PlanError> {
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
    let point =
        vec3(pick.get("point")).ok_or_else(|| field("face", "pick one point on a flat face"))?;
    let text = match params.get("text") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(_) => return Err(field("text", "must be text")),
    };
    if text.chars().count() > MAX_TEXT {
        return Err(field("text", tf("at most {0} characters", &[&MAX_TEXT])));
    }
    if text.contains('\n') {
        return Err(field("text", "one line only"));
    }
    let height = number(params, "height", 5.0, HEIGHT)?;
    let depth = number(params, "depth", 0.4, DEPTH)?;
    let raised = match params.get("relief") {
        None | Some(Value::Null) => false,
        Some(v) => match v.as_str() {
            Some("sunk") => false,
            Some("raised") => true,
            _ => return Err(field("relief", "must be `sunk` or `raised`")),
        },
    };
    Ok(Label {
        body: body.to_string(),
        index,
        point,
        text,
        height,
        depth,
        raised,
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

/// The outward normal of face `index` in a `model.faces` reply, when it is flat.
pub fn face_normal(faces: &Value, index: u64) -> Option<[f64; 3]> {
    let f = faces
        .get("faces")?
        .as_array()?
        .iter()
        .find(|f| f.get("index").and_then(Value::as_u64) == Some(index))?;
    unit(vec3(f.get("plane_normal"))?)
}

/// The sketch's x and y directions on a face with outward normal `n`: x × y = n.
pub fn frame(n: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let x = if n[2].abs() > LEVEL {
        // project world X into the face
        let k = n[0];
        unit([1.0 - k * n[0], -k * n[1], -k * n[2]])?
    } else {
        unit(cross([0.0, 0.0, 1.0], n))?
    };
    let y = cross(n, x);
    Some((x, y))
}

pub fn rounded(a: [f64; 3]) -> [f64; 3] {
    a.map(|v| {
        let r = (v * 1e9).round() / 1e9;
        if r == 0.0 { 0.0 } else { r }
    })
}

pub fn sketch_call(l: &Label, x: [f64; 3], y: [f64; 3]) -> Value {
    json!({
        "plane": { "origin": l.point, "x_dir": rounded(x), "y_dir": rounded(y) },
        "name": "Part label",
    })
}

pub fn text_call(text: &str, height: f64) -> Value {
    json!({
        "text": text,
        "at": [0, 0],
        "height": height,
        "align": "center",
        "vertical_align": "middle",
    })
}

pub fn emboss_call(l: &Label, sketch: &Value) -> Value {
    json!({
        "sketch": sketch,
        "face": l.point,
        "depth": l.depth,
        "mode": if l.raised { "emboss" } else { "deboss" },
        "targets": [l.body],
        "name": "Part label",
    })
}

pub fn reply(l: &Label, text: &str, profiles: Option<u64>) -> Value {
    json!({
        "body": l.body,
        "text": text,
        "height": l.height,
        "depth": l.depth,
        "relief": if l.raised { "raised" } else { "sunk" },
        "profiles": profiles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick() -> Value {
        json!({"face": [{"type": "face", "body": "Block", "index": 3, "point": [20, 10, 0]}]})
    }

    #[test]
    fn requests() {
        let l = request(&pick()).expect("label");
        assert_eq!(
            (l.body.as_str(), l.index, l.text.as_str()),
            ("Block", 3, "")
        );
        assert_eq!((l.height, l.depth, l.raised), (5.0, 0.4, false));
        let mut p = pick();
        p["text"] = json!("  V2 ");
        p["relief"] = json!("raised");
        let l = request(&p).expect("label");
        assert_eq!((l.text.as_str(), l.raised), ("V2", true));
        for (k, v) in [
            ("text", json!("a\nb")),
            ("text", json!("x".repeat(61))),
            ("text", json!(3)),
            ("height", json!(0.5)),
            ("depth", json!(9)),
            ("relief", json!("deep")),
        ] {
            let mut p = pick();
            p[k] = v.clone();
            assert!(request(&p).is_err(), "{k} {v}");
        }
        assert!(request(&json!({"face": []})).is_err());
        assert!(
            request(
                &json!({"face": [{"type": "edge", "body": "B", "index": 1, "point": [0, 0, 0]}]})
            )
            .is_err()
        );
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(p, q)| (p - q).abs() < 1e-9)
    }

    #[test]
    fn text_reads_from_outside() {
        for n in [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.6, 0.0, 0.8],
        ] {
            let (x, y) = frame(n).expect("frame");
            assert!(close(cross(x, y), n), "{n:?}");
            assert!(dot(x, n).abs() < 1e-9);
        }
        // top and bottom: along world X; the bottom's y runs to -Y
        assert_eq!(
            frame([0.0, 0.0, -1.0]).map(|(x, y)| (x, rounded(y))),
            Some(([1.0, 0.0, 0.0], [0.0, -1.0, 0.0]))
        );
        // a side wall: level x, y up
        let (x, y) = frame([1.0, 0.0, 0.0]).expect("frame");
        assert!(close(x, [0.0, 1.0, 0.0]) && close(y, [0.0, 0.0, 1.0]));
    }

    #[test]
    fn calls() {
        let l = request(&pick()).expect("label");
        let (x, y) = frame([0.0, 0.0, -1.0]).expect("frame");
        let s = sketch_call(&l, x, y);
        assert_eq!(s["plane"]["origin"], json!([20.0, 10.0, 0.0]));
        assert_eq!(s["plane"]["y_dir"], json!([0.0, -1.0, 0.0]));
        assert_eq!(text_call("A", 5.0)["align"], json!("center"));
        let e = emboss_call(&l, &json!(2));
        assert_eq!(
            (e["mode"].clone(), e["targets"].clone()),
            (json!("deboss"), json!(["Block"]))
        );
        assert_eq!(reply(&l, "Block", Some(4))["relief"], json!("sunk"));
        let faces = json!({"faces": [{"index": 3, "plane_normal": [0, 0, -2]}, {"index": 4}]});
        assert_eq!(face_normal(&faces, 3), Some([0.0, 0.0, -1.0]));
        assert_eq!(face_normal(&faces, 4), None);
    }
}
