//! Printable edges: rounded edges that face down (a fillet along the bottom or under a ledge)
//! print as an overhang that sags. A 45° chamfer of the same size prints without support. This
//! module picks those rounds and plans the change, pure and testable without the host.
//!
//! A round qualifies when the host's overhang report (`inspect.overhang.report`, along the
//! body's build direction) lists its face, the face is a cylinder, and exactly two flat faces
//! meet it along its length (`model.edges`). The round is deleted with healing (`face.delete`),
//! so the two flat faces meet in a sharp edge again, and that edge gets a chamfer whose width on
//! each face equals the round's (r · tan(θ/2), θ the angle between the faces' normals).
//!
//! A refused host command discards the plugin's whole run, even when the plugin catches it, so
//! nothing is tried and retried: rounds the host would refuse to delete are left out beforehand.
//! Those are rounds that run smoothly into another curved face that is not being deleted too (a
//! chain of rounds, such as rounded vertical edges meeting the bottom round in ball corners).
//! Rounds that meet at a mitre, as on a box with only its bottom edges rounded, can go alone.

use serde_json::{Value, json};

use crate::bottom::{edge_faces, vec3};
use crate::i18n::{t, tf};

/// The overhang limit in degrees from vertical: the chamfer is 45°, so steeper rounds qualify.
pub const LIMIT_DEG: f64 = 45.0;
/// Rounds measured up to this much over the limit are left alone (a 45° chamfer is exactly at
/// the limit, and so is a round's tangent end).
const SLACK_DEG: f64 = 0.5;
/// Cosine above which two directions count as parallel.
const PARALLEL: f64 = 1.0 - 1e-6;
/// Two chamfer widths closer than this go into one chamfer feature, in mm.
const SAME_WIDTH: f64 = 1e-6;

/// One round to turn into a chamfer.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversion {
    /// The round's face name.
    pub name: String,
    /// A point on the round, for `face.delete`.
    pub face_point: [f64; 3],
    /// A point on the sharp edge the deletion leaves, for `solid.chamfer`.
    pub edge_point: [f64; 3],
    /// The chamfer's width on each face, in mm.
    pub width: f64,
}

/// What a body's overhanging rounds come to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub convert: Vec<Conversion>,
    /// Overhanging rounded faces that are not a cylinder between two flat faces (ball corners,
    /// rounds between curved faces).
    pub other: usize,
    /// Inside rounds (a fillet in a corner of the material).
    pub inside: usize,
    /// Rounds whose 45° chamfer would still overhang (between two faces that both face down).
    pub steep: usize,
    /// Rounds in a chain with curved faces that stay: the host would not delete them.
    pub chain: usize,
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
    (len.is_finite() && len > 1e-12).then(|| [a[0] / len, a[1] / len, a[2] / len])
}

/// The indices of the faces the overhang report lists beyond the limit.
pub fn overhanging(report: &Value) -> Vec<u64> {
    report
        .get("faces")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|f| {
            f.get("steepest_angle_deg")
                .and_then(Value::as_f64)
                .is_some_and(|a| a > LIMIT_DEG + SLACK_DEG)
        })
        .filter_map(|f| f.get("face").and_then(Value::as_u64))
        .collect()
}

/// The faces of `model.faces` by index.
fn face_by_index(faces: &Value, index: u64) -> Option<&Value> {
    faces
        .get("faces")?
        .as_array()?
        .iter()
        .find(|f| f.get("index").and_then(Value::as_u64) == Some(index))
}

/// The faces across the edges of face `name`, each with the edge's middle point.
fn neighbours<'a>(edges: &'a Value, name: &str) -> Vec<(&'a str, Option<[f64; 3]>)> {
    edges
        .get("edges")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|e| {
            let n = e.get("name").and_then(Value::as_str)?;
            let other = match edge_faces(n).as_slice() {
                [a, b] if *a == name => *b,
                [a, b] if *b == name => *a,
                _ => return None,
            };
            Some((other, vec3(e.get("mid"))))
        })
        .collect()
}

/// A cylinder face's axis: a point on it and its unit direction.
fn cylinder(faces: &Value, name: &str) -> Option<([f64; 3], [f64; 3])> {
    let f = faces
        .get("faces")?
        .as_array()?
        .iter()
        .find(|f| f.get("name").and_then(Value::as_str) == Some(name))?;
    let c = f.get("cylinder")?;
    Some((vec3(c.get("origin"))?, unit(vec3(c.get("axis"))?)?))
}

/// The direction from a cylinder's axis to `p`: the surface normal there, up to its sign.
fn radial(axis: ([f64; 3], [f64; 3]), p: [f64; 3]) -> Option<[f64; 3]> {
    let (o, d) = axis;
    let v = sub(p, o);
    unit(add_scaled(v, d, -dot(v, d)))
}

/// Whether round `name` may be deleted with the rounds in `going`: every curved face it borders
/// either goes too or meets it at an angle (two cylinders whose normals differ at the edge).
/// Any other curved neighbour (a ball corner, a torus, a free-form face) may run smoothly into
/// it, and the host refuses to delete part of such a chain.
fn alone(faces: &Value, edges: &Value, name: &str, going: &[String]) -> bool {
    let own = cylinder(faces, name);
    neighbours(edges, name).into_iter().all(|(n, mid)| {
        if plane_normal(faces, n).is_some() || going.iter().any(|g| g == n) {
            return true;
        }
        let (Some(a), Some(b), Some(p)) = (own, cylinder(faces, n), mid) else {
            return false;
        };
        match (radial(a, p), radial(b, p)) {
            (Some(na), Some(nb)) => dot(na, nb).abs() < PARALLEL,
            _ => false,
        }
    })
}

fn plane_normal(faces: &Value, name: &str) -> Option<[f64; 3]> {
    let f = faces
        .get("faces")?
        .as_array()?
        .iter()
        .find(|f| f.get("name").and_then(Value::as_str) == Some(name))?;
    unit(vec3(f.get("plane_normal"))?)
}

/// The flat faces that meet the round `name` along its length: the other face of each straight
/// edge of the round that runs parallel to its axis.
fn supports(faces: &Value, edges: &Value, name: &str, axis: [f64; 3]) -> Vec<(String, [f64; 3])> {
    let mut out: Vec<(String, [f64; 3])> = Vec::new();
    for e in edges
        .get("edges")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let Some(edge_name) = e.get("name").and_then(Value::as_str) else {
            continue;
        };
        let pair = edge_faces(edge_name);
        let other = match pair.as_slice() {
            [a, b] if *a == name => *b,
            [a, b] if *b == name => *a,
            _ => continue,
        };
        let (Some(s), Some(t)) = (vec3(e.get("start")), vec3(e.get("end"))) else {
            continue;
        };
        let Some(dir) = unit(sub(t, s)) else {
            continue;
        };
        if dot(dir, axis).abs() < PARALLEL {
            continue;
        }
        if let Some(n) = plane_normal(faces, other)
            && !out.iter().any(|(o, _)| o == other)
        {
            out.push((other.to_string(), n));
        }
    }
    out
}

/// Plans the change for one body. `up` is the build direction (unit length).
pub fn plan(faces: &Value, edges: &Value, report: &Value, up: [f64; 3]) -> Plan {
    let mut plan = Plan::default();
    for index in overhanging(report) {
        let Some(face) = face_by_index(faces, index) else {
            plan.other += 1;
            continue;
        };
        match conversion(faces, edges, face, up) {
            Ok(c) => plan.convert.push(c),
            Err(Kept::Other) => plan.other += 1,
            Err(Kept::Inside) => plan.inside += 1,
            Err(Kept::Steep) => plan.steep += 1,
        }
    }
    // Drop rounds chained to a curved face staying behind, until none is: dropping one can put
    // its neighbours in the same position.
    loop {
        let names: Vec<String> = plan.convert.iter().map(|c| c.name.clone()).collect();
        let before = plan.convert.len();
        plan.convert
            .retain(|c| alone(faces, edges, &c.name, &names));
        let dropped = before - plan.convert.len();
        if dropped == 0 {
            break;
        }
        plan.chain += dropped;
    }
    plan
}

enum Kept {
    Other,
    Inside,
    Steep,
}

fn conversion(
    faces: &Value,
    edges: &Value,
    face: &Value,
    up: [f64; 3],
) -> Result<Conversion, Kept> {
    if face.get("surface_type").and_then(Value::as_str) != Some("cylinder") {
        return Err(Kept::Other);
    }
    let name = face
        .get("name")
        .and_then(Value::as_str)
        .ok_or(Kept::Other)?;
    let cyl = face.get("cylinder").ok_or(Kept::Other)?;
    let axis = vec3(cyl.get("axis")).and_then(unit).ok_or(Kept::Other)?;
    let origin = vec3(cyl.get("origin")).ok_or(Kept::Other)?;
    let r = cyl
        .get("radius")
        .and_then(Value::as_f64)
        .filter(|r| r.is_finite() && *r > 0.0)
        .ok_or(Kept::Other)?;
    let centroid = vec3(face.get("centroid")).ok_or(Kept::Other)?;
    let face_point = vec3(face.get("point")).ok_or(Kept::Other)?;
    let [(_, n1), (_, n2)] =
        <[_; 2]>::try_from(supports(faces, edges, name, axis)).map_err(|_| Kept::Other)?;
    let c = dot(n1, n2);
    if c.abs() > PARALLEL {
        return Err(Kept::Other);
    }
    // The axis point level with the round's middle.
    let on_axis = add_scaled(origin, axis, dot(sub(centroid, origin), axis));
    let s = [n1[0] + n2[0], n1[1] + n2[1], n1[2] + n2[2]];
    if dot(sub(centroid, on_axis), s) <= 0.0 {
        return Err(Kept::Inside);
    }
    // The chamfer faces the faces' mean normal; its overhang must stay within the limit.
    let m = unit(s).ok_or(Kept::Other)?;
    let chamfer_deg = (-dot(m, up)).clamp(0.0, 1.0).asin().to_degrees();
    if chamfer_deg > LIMIT_DEG + SLACK_DEG {
        return Err(Kept::Steep);
    }
    // The sharp corner lies r / (1 + c) along n1 + n2 from the axis; the round touches each
    // face r · tan(θ/2) from it.
    let edge_point = add_scaled(on_axis, s, r / (1.0 + c));
    let width = r * (c.acos() / 2.0).tan();
    Ok(Conversion {
        name: name.to_string(),
        face_point,
        edge_point,
        width,
    })
}

pub fn delete_call(body: &str, points: &[[f64; 3]]) -> Value {
    json!({
        "body": body,
        "faces": points,
        "heal": true,
        "grow": false,
        "name": "Printable edges",
    })
}

pub fn chamfer_call(body: &str, points: &[[f64; 3]], width: f64) -> Value {
    json!({
        "body": body,
        "edges": points,
        "distance": width,
        "tangent_chain": false,
        "name": "Printable edges chamfer",
    })
}

/// The conversions grouped by chamfer width, one chamfer feature per group.
pub fn by_width(convert: &[&Conversion]) -> Vec<(f64, Vec<[f64; 3]>)> {
    let mut groups: Vec<(f64, Vec<[f64; 3]>)> = Vec::new();
    for c in convert {
        match groups
            .iter_mut()
            .find(|(w, _)| (w - c.width).abs() < SAME_WIDTH)
        {
            Some((_, points)) => points.push(c.edge_point),
            None => groups.push((c.width, vec![c.edge_point])),
        }
    }
    groups
}

pub fn body_reply(body: &str, plan: &Plan) -> Value {
    let mut notes = Vec::new();
    if plan.convert.is_empty() && plan.other + plan.inside + plan.steep + plan.chain == 0 {
        notes.push(t("no rounded edge overhangs"));
    }
    if plan.chain > 0 {
        notes.push(tf(
            "{0} round(s) were left: they form a chain with other rounds. Change the fillet in the timeline.",
            &[&plan.chain],
        ));
    }
    if plan.other > 0 {
        notes.push(tf(
            "{0} other rounded face(s) overhang and were left as they are",
            &[&plan.other],
        ));
    }
    if plan.inside > 0 {
        notes.push(tf(
            "{0} inside round(s) overhang and were left as they are",
            &[&plan.inside],
        ));
    }
    if plan.steep > 0 {
        notes.push(tf(
            "{0} round(s) would still overhang as a 45° chamfer and were left",
            &[&plan.steep],
        ));
    }
    json!({
        "body": body,
        "chamfered": plan.convert.len(),
        "left": plan.other + plan.inside + plan.steep + plan.chain,
        "notes": notes,
    })
}

pub fn summary(body: &str, chamfered: usize) -> String {
    tf(
        "{0}: {1} downward round(s) turned into 45° chamfers",
        &[&body, &chamfered],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 20 × 20 × 10 block with its four bottom edges rounded (r 2), as `model.faces`,
    /// `model.edges` and `inspect.overhang.report` describe it, trimmed to what the plan reads.
    fn block() -> (Value, Value, Value) {
        let faces = json!({"faces": [
            {"index": 0, "name": "F2:blend(F1:+x|F1:-z)", "surface_type": "cylinder",
             "cylinder": {"axis": [0, 1, 0], "origin": [18, 0, 2], "radius": 2},
             "centroid": [19.296, 10, 0.776], "point": [19.276, 0.967, 0.46]},
            {"index": 1, "name": "F1:-z", "surface_type": "plane", "plane_normal": [0, 0, -1],
             "point": [10, 10, 0]},
            {"index": 2, "name": "F1:+x", "surface_type": "plane", "plane_normal": [1, 0, 0],
             "point": [20, 10, 6]},
            {"index": 3, "name": "F3:blend(F1:+x|F1:-z)#[F1:+x,F1:-z]", "surface_type": "sphere",
             "centroid": [19, 1, 1], "point": [19, 1, 1]}
        ]});
        let edges = json!({"edges": [
            {"name": "F1:+x|F2:blend(F1:+x|F1:-z)", "start": [20, 0, 2], "end": [20, 20, 2]},
            {"name": "F1:-z|F2:blend(F1:+x|F1:-z)", "start": [18, 2, 0], "end": [18, 18, 0]}
        ]});
        let report = json!({"faces": [
            {"face": 0, "steepest_angle_deg": 89.4},
            {"face": 3, "steepest_angle_deg": 80.0},
            {"face": 2, "steepest_angle_deg": 45.2}
        ]});
        (faces, edges, report)
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    #[test]
    fn bottom_round_becomes_a_chamfer() {
        let (faces, edges, report) = block();
        let p = plan(&faces, &edges, &report, [0.0, 0.0, 1.0]);
        assert_eq!(p.convert.len(), 1);
        assert_eq!((p.other, p.inside, p.steep), (1, 0, 0));
        let c = &p.convert[0];
        assert!(close(c.edge_point, [20.0, 10.0, 0.0]), "{:?}", c.edge_point);
        assert!((c.width - 2.0).abs() < 1e-9);
        assert_eq!(c.face_point, [19.276, 0.967, 0.46]);
    }

    #[test]
    fn printed_on_its_side_the_chamfer_would_overhang() {
        // Built along -X the chamfer, facing (1, 0, -1)/√2, is 45° from vertical: fine.
        let (faces, edges, report) = block();
        let p = plan(&faces, &edges, &report, [-1.0, 0.0, 0.0]);
        assert_eq!(p.convert.len(), 1);
        // Built along (-1, 0, 1)/√2 both faces face down and the chamfer would face straight down.
        let h = 0.5f64.sqrt();
        let p = plan(&faces, &edges, &report, [-h, 0.0, h]);
        assert_eq!((p.convert.len(), p.steep), (0, 1));
    }

    #[test]
    fn rounds_in_a_chain_stay() {
        let (faces, mut edges, report) = block();
        // the bottom round meets a ball corner (face 3), which stays: the host would refuse
        edges["edges"].as_array_mut().expect("edges").push(
            json!({"name": "F2:blend(F1:+x|F1:-z)|F3:blend(F1:+x|F1:-z)#[F1:+x,F1:-z]",
                         "start": [20, 2, 2], "end": [18, 2, 0]}),
        );
        let p = plan(&faces, &edges, &report, [0.0, 0.0, 1.0]);
        assert_eq!((p.convert.len(), p.chain, p.other), (0, 1, 1));
    }

    #[test]
    fn rounds_meeting_at_a_mitre_may_go_alone() {
        let (mut faces, mut edges, report) = block();
        // the next bottom round (along -y) stays, meeting this one at the corner's mitre
        faces["faces"].as_array_mut().expect("faces").push(json!(
            {"index": 4, "name": "F2:blend(F1:-y|F1:-z)", "surface_type": "cylinder",
             "cylinder": {"axis": [1, 0, 0], "origin": [0, 2, 2], "radius": 2}}));
        let mitre = json!({"name": "F2:blend(F1:+x|F1:-z)|F2:blend(F1:-y|F1:-z)",
                           "start": [20, 0, 2], "end": [18, 2, 0], "mid": [19.414, 0.586, 0.586]});
        edges["edges"].as_array_mut().expect("edges").push(mitre);
        let p = plan(&faces, &edges, &report, [0.0, 0.0, 1.0]);
        assert_eq!((p.convert.len(), p.chain), (1, 0));
        // a co-axial round running on smoothly is a chain
        faces["faces"][4]["cylinder"] =
            json!({"axis": [0, 1, 0], "origin": [18, 30, 2], "radius": 2});
        edges["edges"][2]["mid"] = json!([19.414, 20, 0.586]);
        let p = plan(&faces, &edges, &report, [0.0, 0.0, 1.0]);
        assert_eq!((p.convert.len(), p.chain), (0, 1));
    }

    #[test]
    fn inside_rounds_stay() {
        let (mut faces, edges, report) = block();
        // The same round seen from the other side: its middle is on the far side of the axis.
        faces["faces"][0]["centroid"] = json!([16.704, 10, 3.224]);
        let p = plan(&faces, &edges, &report, [0.0, 0.0, 1.0]);
        assert_eq!((p.convert.len(), p.inside), (0, 1));
    }

    #[test]
    fn other_angles_get_the_matching_width() {
        // Faces 120° apart (normals 60° apart): width r · tan(30°).
        let s = 3f64.sqrt() / 2.0;
        let faces = json!({"faces": [
            {"index": 0, "name": "R", "surface_type": "cylinder",
             "cylinder": {"axis": [0, 1, 0], "origin": [0, 0, 0], "radius": 1},
             "centroid": [0.5 * 0.95, 5, -s * 0.95], "point": [0, 0, -1]},
            {"index": 1, "name": "A", "plane_normal": [0, 0, -1], "point": [0, 0, -1]},
            {"index": 2, "name": "B", "plane_normal": [s, 0, -0.5], "point": [0, 0, 0]}
        ]});
        let edges = json!({"edges": [
            {"name": "A|R", "start": [0, 0, -1], "end": [0, 10, -1]},
            {"name": "R|B", "start": [s, 0, -0.5], "end": [s, 10, -0.5]}
        ]});
        let report = json!({"faces": [{"face": 0, "steepest_angle_deg": 89.0}]});
        let p = plan(&faces, &edges, &report, [0.0, 0.0, 1.0]);
        assert_eq!((p.convert.len(), p.steep), (0, 1), "chamfer faces 60° down");
        let p = plan(&faces, &edges, &report, [0.0, 0.0, -1.0]);
        assert_eq!(p.convert.len(), 1);
        let c = &p.convert[0];
        assert!((c.width - (30f64).to_radians().tan()).abs() < 1e-9);
        // corner: (n1 + n2) / (1 + cos 60°) from the axis
        let k = 1.0 / 1.5;
        assert!(
            close(c.edge_point, [s * k, 5.0, -1.5 * k]),
            "{:?}",
            c.edge_point
        );
    }

    #[test]
    fn groups_and_replies() {
        let at = |x: f64, width: f64| Conversion {
            name: format!("R{x}"),
            face_point: [0.0; 3],
            edge_point: [x, 0.0, 0.0],
            width,
        };
        let (a, b, c) = (at(1.0, 2.0), at(2.0, 1.0), at(3.0, 2.0));
        let g = by_width(&[&a, &b, &c]);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].1, vec![[1.0, 0.0, 0.0], [3.0, 0.0, 0.0]]);
        assert_eq!(
            chamfer_call("P", &g[0].1, 2.0)["tangent_chain"],
            json!(false)
        );
        assert_eq!(delete_call("P", &[[1.0, 2.0, 3.0]])["grow"], json!(false));

        let none = body_reply("P", &Plan::default());
        assert_eq!(none["notes"], json!(["no rounded edge overhangs"]));
        let plan = Plan {
            convert: vec![a],
            other: 2,
            inside: 0,
            steep: 0,
            chain: 1,
        };
        let r = body_reply("P", &plan);
        assert_eq!(
            (r["chamfered"].clone(), r["left"].clone()),
            (json!(1), json!(3))
        );
        assert_eq!(r["notes"].as_array().map(Vec::len), Some(2));
        assert_eq!(
            summary("P", 4),
            "P: 4 downward round(s) turned into 45° chamfers"
        );
    }

    #[test]
    fn overhang_limit_has_slack() {
        let report = json!({"faces": [
            {"face": 1, "steepest_angle_deg": 45.3},
            {"face": 2, "steepest_angle_deg": 46.0},
            {"face": 3}
        ]});
        assert_eq!(overhanging(&report), vec![2]);
    }
}
