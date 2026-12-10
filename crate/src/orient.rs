//! Print orientation: pure planning and ranking without host calls, so it can be tested natively.
//!
//! A body can rest on the bed only on a flat face. Every group of coplanar flat faces whose
//! outward normal points the same way is a candidate: printed with that face down, the build
//! direction is the opposite of the normal. For each candidate the host's exact overhang report
//! (`inspect.overhang.report`) gives the overhang area and the plate level; a second report in
//! the opposite direction gives the top, so the height follows. A candidate whose face does not
//! touch the plate (a flat face in a recess) is dropped.
//!
//! Ranking: least overhang area first; within 1 mm² of each other, the larger contact area
//! first; then the lower height.

use crate::i18n::{decimal, t, tf};
use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};

/// Faces closer than this to the plate level count as touching it, in mm.
const ON_PLATE_MM: f64 = 0.01;
/// Two unit normals closer than this (1 − cos) point the same way.
const SAME_DIRECTION: f64 = 1e-6;
/// Overhang areas closer than this count as equal when ranking, in mm².
const OVERHANG_TIE_MM2: f64 = 1.0;

pub const DEFAULT_ANGLE: f64 = 45.0;
const ANGLE: (f64, f64) = (20.0, 80.0);
pub const DEFAULT_CANDIDATES: usize = 24;
const CANDIDATES: (f64, f64) = (1.0, 64.0);
const MAX_BODIES: usize = 16;

/// What the entry was asked to do.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub bodies: Vec<String>,
    pub angle: f64,
    pub candidates: usize,
    pub apply: bool,
    pub rotate: bool,
}

/// A flat resting face: the largest face of its coplanar group, with the group's total area.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// Index of the largest face in the group (from `model.faces`).
    pub face: u64,
    /// A point on that face, for `body.print_face`.
    pub point: [f64; 3],
    /// Outward unit normal; the build direction is its opposite.
    pub normal: [f64; 3],
    /// Total area of the coplanar faces with this normal, in mm².
    pub area: f64,
    /// Offset of the plane along the normal: `normal · point`.
    offset: f64,
}

impl Candidate {
    /// The build direction (up) when this face rests on the plate.
    pub fn up(&self) -> [f64; 3] {
        [-self.normal[0], -self.normal[1], -self.normal[2]]
    }
}

/// A candidate measured by the host.
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    pub candidate: Candidate,
    pub overhang_mm2: f64,
    pub height_mm: f64,
}

impl Evaluation {
    pub fn to_json(&self) -> Value {
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        json!({
            "face": self.candidate.face,
            "point": self.candidate.point,
            "up": self.candidate.up().map(round),
            "overhang_mm2": round(self.overhang_mm2),
            "contact_mm2": round(self.candidate.area),
            "height_mm": round(self.height_mm),
        })
    }
}

/// Reads the entry parameters.
pub fn request(params: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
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
    let angle = number(params, "overhang_angle", ANGLE)?.unwrap_or(DEFAULT_ANGLE);
    let candidates = number(params, "max_candidates", CANDIDATES)?
        .map(|n| n.round() as usize)
        .unwrap_or(DEFAULT_CANDIDATES);
    let apply = match params.get("apply") {
        None | Some(Value::Null) => true,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field("apply", "must be true or false"))?,
    };
    let rotate = match params.get("rotate") {
        None | Some(Value::Null) => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field("rotate", "must be true or false"))?,
    };
    Ok(Request {
        bodies,
        angle,
        candidates,
        apply,
        rotate,
    })
}

fn number(params: &Value, key: &'static str, range: (f64, f64)) -> Result<Option<f64>, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
            if !(n.is_finite() && n >= range.0 && n <= range.1) {
                return Err(field(
                    key,
                    tf("must be between {0} and {1}", &[&range.0, &range.1]),
                ));
            }
            Ok(Some(n))
        }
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

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = dot(v, v).sqrt();
    (len > 1e-9).then(|| [v[0] / len, v[1] / len, v[2] / len])
}

/// The resting candidates from a `model.faces` reply, largest contact area first, at most `max`.
pub fn candidates(faces_reply: &Value, max: usize) -> Vec<Candidate> {
    let mut groups: Vec<Candidate> = Vec::new();
    let mut largest: Vec<f64> = Vec::new();
    let faces = faces_reply
        .get("faces")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    for face in faces {
        if face.get("surface_type").and_then(Value::as_str) != Some("plane") {
            continue;
        }
        let (Some(index), Some(area), Some(normal), Some(point)) = (
            face.get("index").and_then(Value::as_u64),
            face.get("area")
                .and_then(Value::as_f64)
                .filter(|a| a.is_finite() && *a > 0.0),
            vec3(face.get("plane_normal")).and_then(unit),
            vec3(face.get("point")),
        ) else {
            continue;
        };
        let offset = dot(normal, point);
        let found = groups.iter().position(|g| {
            1.0 - dot(g.normal, normal) < SAME_DIRECTION && (g.offset - offset).abs() < ON_PLATE_MM
        });
        match found {
            Some(i) => {
                groups[i].area += area;
                if area > largest[i] {
                    largest[i] = area;
                    groups[i].face = index;
                    groups[i].point = point;
                }
            }
            None => {
                groups.push(Candidate {
                    face: index,
                    point,
                    normal,
                    area,
                    offset,
                });
                largest.push(area);
            }
        }
    }
    groups.sort_by(|a, b| b.area.total_cmp(&a.area).then(a.face.cmp(&b.face)));
    groups.truncate(max);
    groups
}

/// The overhang-report call for a build direction.
pub fn report_call(body: &str, up: [f64; 3], angle: f64) -> Value {
    json!({ "body": body, "direction": up, "angle": angle })
}

/// Measures a candidate from the report along its build direction (`up`) and the report along
/// the opposite direction (`down`). `None` when the face does not touch the plate or a report
/// lacks what is needed.
pub fn evaluate(candidate: &Candidate, up: &Value, down: &Value) -> Option<Evaluation> {
    let plate = up.get("plate_level_mm").and_then(Value::as_f64)?;
    let top = -down.get("plate_level_mm").and_then(Value::as_f64)?;
    let overhang = up
        .get("total_area_mm2")
        .and_then(Value::as_f64)
        .filter(|a| a.is_finite())?
        .max(0.0);
    let face_level = dot(candidate.point, candidate.up());
    if (face_level - plate).abs() > ON_PLATE_MM || !plate.is_finite() || !top.is_finite() {
        return None;
    }
    Some(Evaluation {
        candidate: candidate.clone(),
        overhang_mm2: overhang,
        height_mm: (top - plate).max(0.0),
    })
}

/// Sorts evaluations best first.
pub fn rank(evaluations: &mut [Evaluation]) {
    evaluations.sort_by(|a, b| {
        let overhang = if (a.overhang_mm2 - b.overhang_mm2).abs() <= OVERHANG_TIE_MM2 {
            std::cmp::Ordering::Equal
        } else {
            a.overhang_mm2.total_cmp(&b.overhang_mm2)
        };
        overhang
            .then(b.candidate.area.total_cmp(&a.candidate.area))
            .then(a.height_mm.total_cmp(&b.height_mm))
            .then(a.candidate.face.cmp(&b.candidate.face))
    });
}

/// The `body.print_face` call that lays the body on the best face.
pub fn print_face_call(body: &str, best: &Evaluation) -> Value {
    json!({ "body": body, "point": best.candidate.point })
}

/// The `solid.move` call that turns the body so the best face lies on the XY plane (Z = 0),
/// facing down: a turn about a line through the face's point, then a shift along Z. `None` when
/// the body already lies that way.
pub fn move_call(body: &str, best: &Evaluation) -> Option<Value> {
    let n = best.candidate.normal;
    let p = best.candidate.point;
    let down = [0.0, 0.0, -1.0];
    let cos = dot(n, down).clamp(-1.0, 1.0);
    let shift = -p[2];
    let mut call = json!({ "bodies": [body] });
    let turns = cos < 1.0 - SAME_DIRECTION;
    if turns {
        // n × down; for n pointing straight up any horizontal axis works.
        let axis = unit([-n[1], n[0], 0.0]).unwrap_or([1.0, 0.0, 0.0]);
        call["axis"] = json!(axis);
        call["origin"] = json!(p);
        call["angle"] = json!(format!("{} deg", cos.acos().to_degrees()));
    }
    if shift.abs() > 1e-9 {
        call["translate"] = json!([0.0, 0.0, shift]);
    }
    (turns || shift.abs() > 1e-9).then_some(call)
}

/// Where the best face's point is after `move_call`.
pub fn moved_point(best: &Evaluation) -> [f64; 3] {
    let p = best.candidate.point;
    [p[0], p[1], 0.0]
}

/// One body's part of the reply: the best orientation, up to four runners-up, and whether it
/// was applied.
pub fn body_reply(body: &str, ranked: &[Evaluation], applied: bool, rotated: bool) -> Value {
    match ranked.first() {
        Some(best) => json!({
            "body": body,
            "best": best.to_json(),
            "alternatives": ranked.iter().skip(1).take(4).map(Evaluation::to_json).collect::<Vec<_>>(),
            "checked": ranked.len(),
            "applied": applied,
            "rotated": rotated,
        }),
        None => json!({
            "body": body,
            "best": null,
            "checked": 0,
            "applied": false,
            "rotated": false,
            "note": t("no flat face to rest on"),
        }),
    }
}

/// A one-line summary for the log.
pub fn summary(body: &str, ranked: &[Evaluation], applied: bool, rotated: bool) -> String {
    match ranked.first() {
        Some(b) => format!(
            "{}{}{}",
            tf(
                "{0}: best face {1} (overhang {2} mm², contact {3} mm², height {4} mm)",
                &[
                    &body,
                    &b.candidate.face,
                    &decimal(b.overhang_mm2, 0),
                    &decimal(b.candidate.area, 0),
                    &decimal(b.height_mm, 1),
                ],
            ),
            if rotated {
                t(", turned onto it")
            } else {
                String::new()
            },
            if applied {
                t(", set as print face")
            } else {
                String::new()
            }
        ),
        None => tf("{0}: no flat face to rest on", &[&body]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(index: u64, area: f64, normal: [f64; 3], point: [f64; 3]) -> Value {
        json!({"index": index, "area": area, "plane_normal": normal, "point": point, "surface_type": "plane"})
    }

    fn report(area: f64, plate: f64) -> Value {
        json!({"total_area_mm2": area, "plate_level_mm": plate})
    }

    #[test]
    fn request_reads_picks_and_defaults() {
        let r = request(&json!({"bodies": [{"type": "body", "name": "A"}, {"type": "face", "body": "B", "index": 1}, "A"]}))
            .expect("request");
        assert_eq!(r.bodies, vec!["A".to_string(), "B".to_string()]);
        assert_eq!(r.angle, DEFAULT_ANGLE);
        assert_eq!(r.candidates, DEFAULT_CANDIDATES);
        assert!(r.apply);
        let r = request(
            &json!({"bodies": ["A"], "overhang_angle": 60, "max_candidates": 4, "apply": false}),
        )
        .expect("request");
        assert_eq!((r.angle, r.candidates, r.apply), (60.0, 4, false));
        assert!(!r.rotate);
        assert!(
            request(&json!({"bodies": ["A"], "rotate": true}))
                .expect("request")
                .rotate
        );
    }

    #[test]
    fn request_refuses_bad_input() {
        for v in [
            json!({}),
            json!({"bodies": []}),
            json!({"bodies": [{"type": "vertex"}]}),
            json!({"bodies": ["A"], "overhang_angle": 5}),
            json!({"bodies": ["A"], "max_candidates": 0}),
            json!({"bodies": ["A"], "apply": "yes"}),
            json!({"bodies": vec!["A"; 17].iter().enumerate().map(|(i, _)| format!("B{i}")).collect::<Vec<_>>()}),
        ] {
            assert!(request(&v).is_err(), "{v}");
        }
    }

    #[test]
    fn candidates_group_coplanar_faces_and_skip_curved() {
        let reply = json!({"faces": [
            face(0, 100.0, [0.0, 0.0, -1.0], [1.0, 1.0, 0.0]),
            face(1, 300.0, [0.0, 0.0, -1.0], [9.0, 1.0, 0.0]),
            face(2, 50.0, [0.0, 0.0, -1.0], [1.0, 1.0, 5.0]),
            face(3, 80.0, [1.0, 0.0, 0.0], [10.0, 1.0, 1.0]),
            {"index": 4, "area": 900.0, "surface_type": "cylinder"},
            {"index": 5, "area": 10.0, "plane_normal": [0, 0, 0], "point": [0, 0, 0], "surface_type": "plane"},
        ]});
        let c = candidates(&reply, 24);
        assert_eq!(c.len(), 3);
        assert_eq!((c[0].face, c[0].area), (1, 400.0));
        assert_eq!(c[0].point, [9.0, 1.0, 0.0]);
        assert_eq!(c[0].up(), [-0.0, -0.0, 1.0]);
        assert_eq!(c[1].face, 3);
        assert_eq!(c[2].face, 2);
        assert_eq!(candidates(&reply, 1).len(), 1);
        assert!(candidates(&json!(null), 24).is_empty());
    }

    #[test]
    fn evaluate_keeps_faces_on_the_plate_only() {
        let c = candidates(
            &json!({"faces": [face(0, 100.0, [0.0, 0.0, -1.0], [1.0, 1.0, 2.0])]}),
            1,
        );
        let e = evaluate(&c[0], &report(12.0, 2.0), &report(0.0, -30.0)).expect("on plate");
        assert_eq!((e.overhang_mm2, e.height_mm), (12.0, 28.0));
        assert!(evaluate(&c[0], &report(12.0, 0.0), &report(0.0, -30.0)).is_none());
        assert!(evaluate(&c[0], &json!({}), &report(0.0, -30.0)).is_none());
        let e = evaluate(&c[0], &report(-0.0, 2.0), &report(0.0, -30.0)).expect("on plate");
        assert_eq!(e.overhang_mm2, 0.0);
    }

    fn eval(face: u64, overhang: f64, area: f64, height: f64) -> Evaluation {
        Evaluation {
            candidate: Candidate {
                face,
                point: [0.0; 3],
                normal: [0.0, 0.0, -1.0],
                area,
                offset: 0.0,
            },
            overhang_mm2: overhang,
            height_mm: height,
        }
    }

    #[test]
    fn rank_prefers_less_overhang_then_contact_then_height() {
        let mut list = vec![
            eval(1, 600.0, 800.0, 10.0),
            eval(2, 0.5, 200.0, 40.0),
            eval(3, 0.0, 800.0, 40.0),
            eval(4, 0.0, 800.0, 20.0),
        ];
        rank(&mut list);
        let order: Vec<u64> = list.iter().map(|e| e.candidate.face).collect();
        assert_eq!(order, vec![4, 3, 2, 1]);
    }

    #[test]
    fn reply_names_best_and_alternatives() {
        let list = vec![eval(4, 0.0, 800.0, 20.0), eval(3, 1.0, 600.0, 40.0)];
        let r = body_reply("L", &list, true, false);
        assert_eq!(r["best"]["face"], 4);
        assert_eq!(r["alternatives"].as_array().map(Vec::len), Some(1));
        assert_eq!(r["applied"], true);
        assert_eq!(body_reply("S", &[], false, false)["best"], Value::Null);
        assert!(summary("L", &list, true, false).contains("set as print face"));
        assert_eq!(print_face_call("L", &list[0])["body"], "L");
        assert_eq!(
            report_call("L", [0.0, 0.0, 1.0], 45.0),
            json!({"body": "L", "direction": [0.0, 0.0, 1.0], "angle": 45.0})
        );
    }

    fn at(normal: [f64; 3], point: [f64; 3]) -> Evaluation {
        let mut e = eval(0, 0.0, 1.0, 1.0);
        e.candidate.normal = normal;
        e.candidate.point = point;
        e
    }

    #[test]
    fn move_turns_the_best_face_down_onto_z0() {
        assert!(move_call("B", &at([0.0, 0.0, -1.0], [1.0, 2.0, 0.0])).is_none());
        let shift = move_call("B", &at([0.0, 0.0, -1.0], [1.0, 2.0, 5.0])).expect("shift");
        assert_eq!(shift["translate"], json!([0.0, 0.0, -5.0]));
        assert!(shift.get("angle").is_none());
        let flip = move_call("B", &at([0.0, 0.0, 1.0], [1.0, 2.0, 40.0])).expect("flip");
        assert_eq!(flip["axis"], json!([1.0, 0.0, 0.0]));
        assert_eq!(flip["angle"], "180 deg");
        assert_eq!(flip["origin"], json!([1.0, 2.0, 40.0]));
        assert_eq!(flip["translate"], json!([0.0, 0.0, -40.0]));
        let side = move_call("B", &at([1.0, 0.0, 0.0], [40.0, 3.0, 4.0])).expect("side");
        assert_eq!(side["axis"], json!([0.0, 1.0, 0.0]));
        assert_eq!(side["angle"], "90 deg");
        assert_eq!(
            moved_point(&at([1.0, 0.0, 0.0], [40.0, 3.0, 4.0])),
            [40.0, 3.0, 0.0]
        );
    }

    #[test]
    fn hostile_params_never_panic() {
        for v in [
            json!(null),
            json!([]),
            json!({"bodies": "x"}),
            json!({"bodies": [null, 1, {}]}),
            json!({"bodies": ["A"], "overhang_angle": f64::MAX}),
            json!({"bodies": ["A"], "max_candidates": -1}),
            json!({"faces": [{"plane_normal": "x"}]}),
        ] {
            let _ = request(&v);
            let _ = candidates(&v, 24);
            let c = Candidate {
                face: 0,
                point: [0.0; 3],
                normal: [0.0, 0.0, -1.0],
                area: 1.0,
                offset: 0.0,
            };
            let _ = evaluate(&c, &v, &v);
        }
    }
}
