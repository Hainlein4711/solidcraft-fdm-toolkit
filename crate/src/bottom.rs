//! Elephant-foot chamfer: a small 45° chamfer on every edge of the face a body is printed on,
//! pure and testable without the host.
//!
//! The first layer is squashed onto the plate and comes out wider than drawn, so outlines grow
//! and holes shrink at the bottom. A chamfer the size of that bulge on the bottom edges takes it
//! back. The bottom is the body's print face (`body.print_faces`) and every planar face in its
//! plane; without a print face it is every face pointing straight down (-Z) at the body's lowest
//! Z. Edges are picked by name from `model.edges` (`<face A>|<face B>`), so the choice uses the
//! exact model, and the chamfer is SolidCraft's own `solid.chamfer`, one feature per body.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, t, tf};

const SIZE: (f64, f64) = (0.1, 2.0);
const DEFAULT_SIZE: f64 = 0.4;
/// Normals closer than this (cosine) count as the same direction.
const SAME_DIRECTION: f64 = 1.0 - 1e-6;
/// Faces nearer than this to the bottom plane lie in it, in mm.
const IN_PLANE: f64 = 0.01;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub bodies: Vec<String>,
    pub size: f64,
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let bodies = crate::split::bodies(params)?;
    let size = match params.get("size") {
        None | Some(Value::Null) => DEFAULT_SIZE,
        Some(v) => {
            let n = v
                .as_f64()
                .ok_or_else(|| field("size", "must be a number"))?;
            if !(n.is_finite() && n >= SIZE.0 && n <= SIZE.1) {
                return Err(field(
                    "size",
                    tf("must be between {0} and {1}", &[&SIZE.0, &SIZE.1]),
                ));
            }
            n
        }
    };
    Ok(Request { bodies, size })
}

pub fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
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

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The planar faces of a `model.faces` reply: name, normal, a point on it.
fn planes(faces: &Value) -> Vec<(String, [f64; 3], [f64; 3])> {
    faces
        .get("faces")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|f| {
            let name = f.get("name")?.as_str()?.to_string();
            let n = vec3(f.get("plane_normal"))?;
            let p = vec3(f.get("point"))?;
            Some((name, n, p))
        })
        .collect()
}

/// The names of the faces the body stands on. `down` is the direction into the plate (the print
/// face's normal, or -Z). `level` is the plate's position along `down`: with a print face, its
/// plane (`None`: take it from the print face); without one, the body's lowest point, so that
/// a body with no flat face at its lowest point has no bottom.
pub fn bottom_faces(
    faces: &Value,
    down: [f64; 3],
    print_face: Option<&str>,
    min_z: f64,
) -> Vec<String> {
    let planes = planes(faces);
    let level = match print_face {
        Some(name) => match planes.iter().find(|(n, _, _)| n == name) {
            Some((_, _, p)) => dot(*p, down),
            None => return Vec::new(),
        },
        None => -min_z,
    };
    planes
        .into_iter()
        .filter(|(_, n, p)| {
            dot(*n, down) > SAME_DIRECTION && (dot(*p, down) - level).abs() < IN_PLANE
        })
        .map(|(name, _, _)| name)
        .collect()
}

/// The two faces of an edge name from `model.edges` (`<face A>|<face B>`). Face names hold `|`
/// themselves (`F2:blend(F1:+x|F1:-z)`, `…#[F1:-y,F1:-z]`), so only a `|` outside brackets
/// separates them.
pub fn edge_faces(name: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (i, ch) in name.char_indices() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '|' if depth == 0 => {
                out.push(&name[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&name[start..]);
    out
}

/// A point on each edge that bounds a bottom face, from a `model.edges` reply.
pub fn bottom_edges(edges: &Value, bottom: &[String]) -> Vec<[f64; 3]> {
    edges
        .get("edges")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|e| {
            e.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| edge_faces(n).iter().any(|f| bottom.iter().any(|b| b == f)))
        })
        .filter_map(|e| vec3(e.get("mid")))
        .collect()
}

pub fn chamfer_call(body: &str, edges: &[[f64; 3]], size: f64) -> Value {
    json!({
        "body": body,
        "edges": edges,
        "distance": size,
        "tangent_chain": false,
        "name": "Elephant foot chamfer",
    })
}

/// The reply for one body.
pub fn body_reply(body: &str, size: f64, chamfered: usize, faces: usize) -> Value {
    let note = (faces == 0).then(|| t("no flat face at the bottom"));
    json!({
        "body": body,
        "size": size,
        "bottom_faces": faces,
        "chamfered": chamfered,
        "note": note,
    })
}

/// A one-line summary for the log.
pub fn summary(body: &str, size: f64, chamfered: usize) -> String {
    tf(
        "{0}: {1} bottom edge(s) chamfered by {2} mm",
        &[&body, &chamfered, &decimal(size, 2)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faces() -> Value {
        json!({"faces": [
            {"name": "F1:+z", "plane_normal": [0, 0, 1], "point": [5, 5, 10]},
            {"name": "F1:-z", "plane_normal": [0, 0, -1], "point": [5, 5, 0]},
            {"name": "F3:-z", "plane_normal": [0, 0, -1], "point": [40, 5, 0]},
            {"name": "F2:-z", "plane_normal": [0, 0, -1], "point": [5, 5, 4]},
            {"name": "F1:+x", "plane_normal": [1, 0, 0], "point": [30, 5, 5]},
            {"name": "F2:side", "point": [12, 8, 5]}
        ]})
    }

    #[test]
    fn bottom_as_modelled() {
        // F2:-z points down too, but 4 mm above the plate (a step)
        assert_eq!(
            bottom_faces(&faces(), [0.0, 0.0, -1.0], None, 0.0),
            vec!["F1:-z".to_string(), "F3:-z".to_string()]
        );
        // a body whose lowest point is not on a flat face
        assert!(bottom_faces(&faces(), [0.0, 0.0, -1.0], None, -2.0).is_empty());
    }

    #[test]
    fn bottom_on_a_print_face() {
        assert_eq!(
            bottom_faces(&faces(), [1.0, 0.0, 0.0], Some("F1:+x"), 0.0),
            vec!["F1:+x".to_string()]
        );
        assert!(bottom_faces(&faces(), [1.0, 0.0, 0.0], Some("missing"), 0.0).is_empty());
    }

    #[test]
    fn edges_of_the_bottom() {
        let edges = json!({"edges": [
            {"name": "F1:+z|F1:-x", "mid": [0, 10, 10]},
            {"name": "F1:-x|F1:-z", "mid": [0, 10, 0]},
            {"name": "F1:-z|F2:side", "mid": [12.55, 8.27, 0]},
            {"name": "F1:-zz|F1:+y", "mid": [1, 1, 1]},
            {"name": null, "mid": [2, 2, 2]},
            {"name": "F1:+y|F1:-z", "mid": [15]}
        ]});
        assert_eq!(
            bottom_edges(&edges, &["F1:-z".to_string()]),
            vec![[0.0, 10.0, 0.0], [12.55, 8.27, 0.0]]
        );
    }

    #[test]
    fn edge_names_with_rounds() {
        assert_eq!(edge_faces("F1:+x|F1:-z"), vec!["F1:+x", "F1:-z"]);
        assert_eq!(
            edge_faces("F1:+x|F2:blend(F1:+x|F1:-z)"),
            vec!["F1:+x", "F2:blend(F1:+x|F1:-z)"]
        );
        assert_eq!(
            edge_faces("F2:blend(F1:-y|F1:-z)#[F1:-y,F1:-z]|F1:-y"),
            vec!["F2:blend(F1:-y|F1:-z)#[F1:-y,F1:-z]", "F1:-y"]
        );
        // a round's name holding the bottom face does not make its edges bottom edges
        let edges = json!({"edges": [
            {"name": "F1:+x|F2:blend(F1:+x|F1:-z)", "mid": [20, 10, 2]}
        ]});
        assert!(bottom_edges(&edges, &["F1:-z".to_string()]).is_empty());
    }

    #[test]
    fn requests() {
        let r = request(&json!({"bodies": ["A"]})).expect("request");
        assert_eq!(r.size, 0.4);
        for p in [
            json!({}),
            json!({"bodies": ["A"], "size": 5}),
            json!({"bodies": ["A"], "size": "x"}),
        ] {
            assert!(request(&p).is_err(), "{p}");
        }
    }

    #[test]
    fn calls_and_replies() {
        let c = chamfer_call("Part", &[[0.0, 10.0, 0.0]], 0.4);
        assert_eq!(c["tangent_chain"], json!(false));
        assert_eq!(c["edges"], json!([[0.0, 10.0, 0.0]]));
        assert_eq!(body_reply("P", 0.4, 5, 1)["note"], Value::Null);
        assert_eq!(
            body_reply("P", 0.4, 0, 0)["note"],
            json!("no flat face at the bottom")
        );
        assert_eq!(
            summary("P", 0.4, 5),
            "P: 5 bottom edge(s) chamfered by 0.4 mm"
        );
    }
}
