//! Part label: text sunk into (or raised from) a flat face, centred on the point picked, so
//! printed parts can be told apart. Pure and testable without the host.
//!
//! The sketch lies in the face's plane, its origin at the picked point. Its x axis runs along
//! world X on faces that point up or down, else level along the face; its y axis completes the
//! frame so that the face's outward normal is x × y and the text reads from outside, also on the
//! bottom face. The text is SolidCraft's own sketch text, the relief its Emboss feature.
//!
//! A colour inlay fills the relief flush with the face, as a body of its own for a second filament:
//! the text, or areas of the user's own sketch, is extruded into the part as one body, clipped to
//! the part (so nothing sticks out beside the face) and then cut out of the part. Both bodies
//! together are exactly the part as it was.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{t, tf};

const HEIGHT: (f64, f64) = (1.0, 50.0);
const DEPTH: (f64, f64) = (0.1, 5.0);
const MAX_TEXT: usize = 60;
const MAX_FONT: usize = 200;
/// Faces whose normal is this close to ±Z count as up or down (cosine).
const LEVEL: f64 = 0.9;
/// A sketch this close to the face (mm) lies on it.
const ON_FACE: f64 = 1e-4;
/// SolidCraft's limit for a body's name is 128 characters; the rest is for " inlay (999)".
const MAX_BODY_NAME: usize = 110;
/// The inlay's colours: the choice in the dialog and what the body gets.
const COLOURS: [(&str, &str); 8] = [
    ("black", "#202020"),
    ("white", "#f5f5f5"),
    ("grey", "#808080"),
    ("red", "#d32f2f"),
    ("orange", "#f57c00"),
    ("yellow", "#fbc02d"),
    ("green", "#388e3c"),
    ("blue", "#1976d2"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Relief {
    Sunk,
    Raised,
    Inlay,
}

impl Relief {
    fn name(self) -> &'static str {
        match self {
            Relief::Sunk => "sunk",
            Relief::Raised => "raised",
            Relief::Inlay => "inlay",
        }
    }
}

/// Closed areas of one of the user's sketches.
#[derive(Debug, Clone, PartialEq)]
pub struct Areas {
    pub sketch: u64,
    pub picked: Vec<u64>,
    /// Every closed area of the sketch, not only the picked ones.
    pub whole: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub body: String,
    pub index: u64,
    pub point: [f64; 3],
    /// Empty: the body's name.
    pub text: String,
    /// Empty: built-in Liberation Sans.
    pub font: String,
    pub height: f64,
    pub depth: f64,
    pub relief: Relief,
    /// The inlay's shape, when it is not the text.
    pub areas: Option<Areas>,
    pub colour: &'static str,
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

fn areas(params: &Value) -> Result<Areas, PlanError> {
    let missing = || field("profiles", "pick at least one closed area of a sketch");
    let picks = params
        .get("profiles")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(missing)?;
    let mut found: Option<Areas> = None;
    for pick in picks {
        if pick.get("type").and_then(Value::as_str) != Some("profile") {
            return Err(missing());
        }
        let number = |key| pick.get(key).and_then(Value::as_u64).ok_or_else(missing);
        let (sketch, index) = (number("sketch")?, number("index")?);
        let a = found.get_or_insert_with(|| Areas {
            sketch,
            picked: Vec::new(),
            whole: false,
        });
        if a.sketch != sketch {
            return Err(field("profiles", "pick areas of one sketch only"));
        }
        if !a.picked.contains(&index) {
            a.picked.push(index);
        }
    }
    let mut a = found.ok_or_else(missing)?;
    a.whole = match params.get("whole_sketch") {
        None | Some(Value::Null) => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field("whole_sketch", "must be true or false"))?,
    };
    Ok(a)
}

fn colour(params: &Value) -> Result<&'static str, PlanError> {
    let name = match params.get("colour") {
        None | Some(Value::Null) => "black",
        Some(v) => v.as_str().unwrap_or_default(),
    };
    COLOURS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, hex)| *hex)
        .ok_or_else(|| field("colour", "pick a colour from the list"))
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
    let font = match params.get("font") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(_) => return Err(field("font", "must be text")),
    };
    if font.chars().count() > MAX_FONT {
        return Err(field("font", tf("at most {0} characters", &[&MAX_FONT])));
    }
    if font.contains('\n') || font.contains('\r') {
        return Err(field("font", "one line only"));
    }
    let height = number(params, "height", 5.0, HEIGHT)?;
    let depth = number(params, "depth", 0.4, DEPTH)?;
    let relief = match params.get("relief") {
        None | Some(Value::Null) => Relief::Sunk,
        Some(v) => match v.as_str() {
            Some("sunk") => Relief::Sunk,
            Some("raised") => Relief::Raised,
            Some("inlay") => Relief::Inlay,
            _ => return Err(field("relief", "must be `sunk`, `raised` or `inlay`")),
        },
    };
    let inlay = relief == Relief::Inlay;
    let from_sketch = inlay && crate::host::second(params, "shape", ["text", "sketch"])?;
    let areas = if from_sketch {
        Some(areas(params)?)
    } else {
        None
    };
    let colour = if inlay { colour(params)? } else { "" };
    Ok(Label {
        body: body.to_string(),
        index,
        point,
        text,
        font,
        height,
        depth,
        relief,
        areas,
        colour,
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

pub fn text_call(text: &str, height: f64, font: &str) -> Value {
    let mut call = json!({
        "text": text,
        "at": [0, 0],
        "height": height,
        "align": "center",
        "vertical_align": "middle",
    });
    if !font.is_empty() {
        call["font"] = json!(font);
    }
    call
}

pub fn emboss_call(l: &Label, sketch: &Value) -> Value {
    json!({
        "sketch": sketch,
        "face": l.point,
        "depth": l.depth,
        "mode": if l.relief == Relief::Raised { "emboss" } else { "deboss" },
        "targets": [l.body],
        "name": "Part label",
    })
}

/// The plane of sketch `id` in a `document.inspect` reply: a point on it and its normal.
pub fn sketch_plane(doc: &Value, id: u64) -> Option<([f64; 3], [f64; 3])> {
    let plane = doc
        .get("sketches")?
        .as_array()?
        .iter()
        .find(|s| s.get("id").and_then(Value::as_u64) == Some(id))?
        .get("plane")?;
    let normal = cross(vec3(plane.get("x_dir"))?, vec3(plane.get("y_dir"))?);
    Some((vec3(plane.get("origin"))?, unit(normal)?))
}

/// The Extrude call that makes the inlay's body, from the face into the part. `sketch` is the
/// sketch, `plane` a point on it and its normal, `n` the face's outward normal.
pub fn inlay_call(
    l: &Label,
    sketch: &Value,
    plane: ([f64; 3], [f64; 3]),
    n: [f64; 3],
) -> Result<Value, PlanError> {
    let (origin, normal) = plane;
    let facing = dot(normal, n);
    if facing.abs() < 1.0 - 1e-9 {
        return Err(field(
            "profiles",
            "the sketch must lie on the picked face or parallel to it",
        ));
    }
    let to_face = dot(
        [
            l.point[0] - origin[0],
            l.point[1] - origin[1],
            l.point[2] - origin[2],
        ],
        normal,
    );
    let name = if l.body.chars().count() > MAX_BODY_NAME {
        "Inlay".to_string()
    } else {
        format!("{} inlay", l.body)
    };
    let mut call = json!({
        "sketch": sketch,
        "distance": l.depth,
        "direction": if facing > 0.0 { "negative" } else { "positive" },
        "operation": "new",
        "touching": "one_body",
        "body_name": name,
        "name": "Colour inlay",
    });
    if to_face.abs() > ON_FACE {
        call["start_offset"] = json!((to_face * 1e9).round() / 1e9);
    }
    if let Some(a) = l.areas.as_ref().filter(|a| !a.whole) {
        call["profiles"] = json!(a.picked);
        call["exact_regions"] = json!(true);
    }
    Ok(call)
}

/// Keeps only what lies inside the part, then takes that out of the part.
pub fn fit_calls(l: &Label, inlay: &str) -> [Value; 2] {
    [
        json!({
            "target": inlay,
            "tools": [l.body],
            "operation": "intersect",
            "keep_tools": true,
            "name": "Colour inlay outline",
        }),
        json!({
            "target": l.body,
            "tools": [inlay],
            "operation": "cut",
            "keep_tools": true,
            "name": "Colour inlay pocket",
        }),
    ]
}

pub fn colour_call(l: &Label, inlay: &str) -> Value {
    json!({ "bodies": [inlay], "color": l.colour })
}

pub fn inlay_reply(l: &Label, inlay: &str, text: Option<&str>) -> Value {
    json!({
        "body": l.body,
        "inlay": inlay,
        "text": text,
        "sketch": l.areas.as_ref().map(|a| a.sketch),
        "depth": l.depth,
        "relief": l.relief.name(),
        "notes": [t("Export both bodies together and keep them in place in the slicer as parts of one object; give the inlay its own filament.")],
    })
}

pub fn reply(l: &Label, text: &str, profiles: Option<u64>) -> Value {
    json!({
        "body": l.body,
        "text": text,
        "height": l.height,
        "depth": l.depth,
        "relief": l.relief.name(),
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
        assert_eq!((l.height, l.depth, l.relief), (5.0, 0.4, Relief::Sunk));
        let mut p = pick();
        p["text"] = json!("  V2 ");
        p["font"] = json!("  Liberation Sans ");
        p["relief"] = json!("raised");
        let l = request(&p).expect("label");
        assert_eq!(
            (l.text.as_str(), l.font.as_str(), l.relief),
            ("V2", "Liberation Sans", Relief::Raised)
        );
        assert_eq!(
            text_call(&l.text, l.height, &l.font).get("font"),
            Some(&json!("Liberation Sans"))
        );
        assert_eq!(text_call("A", 5.0, "").get("font"), None);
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

    fn inlay(profiles: Value) -> Value {
        let mut p = pick();
        p["relief"] = json!("inlay");
        p["shape"] = json!("sketch");
        p["profiles"] = profiles;
        p
    }

    #[test]
    fn inlay_requests() {
        let mut p = pick();
        p["relief"] = json!("inlay");
        let l = request(&p).expect("text inlay");
        assert_eq!((l.areas, l.colour), (None, "#202020"));
        p["colour"] = json!("pink");
        assert!(request(&p).is_err());
        // The colour and the sketch count for an inlay only.
        p["relief"] = json!("sunk");
        p["shape"] = json!("sketch");
        assert_eq!(request(&p).expect("label").areas, None);

        let area = |sketch, index| json!({"type": "profile", "sketch": sketch, "index": index});
        let l = request(&inlay(json!([area(2, 0), area(2, 3), area(2, 0)]))).expect("inlay");
        let a = l.areas.expect("areas");
        assert_eq!((a.sketch, a.picked, a.whole), (2, vec![0, 3], false));
        for bad in [
            json!(null),
            json!([]),
            json!([{"type": "face"}]),
            json!([{"type": "profile", "sketch": -1, "index": 0}]),
            json!([area(2, 0), area(3, 0)]),
        ] {
            assert!(request(&inlay(bad.clone())).is_err(), "{bad}");
        }
        let mut p = inlay(json!([area(2, 0)]));
        p["whole_sketch"] = json!("yes");
        assert!(request(&p).is_err());
    }

    #[test]
    fn inlay_goes_from_the_face_into_the_part() {
        let mut p = inlay(json!([{"type": "profile", "sketch": 2, "index": 1}]));
        let l = request(&p).expect("inlay"); // on the bottom, z = 0
        let down = [0.0, 0.0, -1.0];
        let at = |z: f64, nz: f64| ([5.0, 5.0, z], [0.0, 0.0, nz]);
        // drawn on the face from outside: against the sketch's normal
        let c = inlay_call(&l, &json!(2), at(0.0, -1.0), down).expect("call");
        assert_eq!(c["direction"], "negative");
        assert!(c.get("start_offset").is_none());
        assert_eq!(c["profiles"], json!([1]));
        assert_eq!(c["body_name"], "Block inlay");
        // drawn 3 mm below, looking up: along the normal, starting at the face
        let c = inlay_call(&l, &json!(2), at(-3.0, 1.0), down).expect("call");
        assert_eq!(
            (&c["direction"], &c["start_offset"]),
            (&json!("positive"), &json!(3.0))
        );
        // a sketch on another plane
        assert!(inlay_call(&l, &json!(2), ([0.0; 3], [1.0, 0.0, 0.0]), down).is_err());
        p["whole_sketch"] = json!(true);
        let mut l = request(&p).expect("inlay");
        l.body = "x".repeat(120);
        let c = inlay_call(&l, &json!(2), at(0.0, -1.0), down).expect("call");
        assert!(c.get("profiles").is_none());
        assert_eq!(c["body_name"], "Inlay");
    }

    #[test]
    fn inlay_is_clipped_then_cut_out_of_the_part() {
        let mut p = pick();
        p["relief"] = json!("inlay");
        p["colour"] = json!("red");
        let l = request(&p).expect("inlay");
        let [clip, cut] = fit_calls(&l, "Block inlay (2)");
        assert_eq!(
            (&clip["target"], &clip["operation"]),
            (&json!("Block inlay (2)"), &json!("intersect"))
        );
        assert_eq!(
            (&cut["target"], &cut["operation"]),
            (&json!("Block"), &json!("cut"))
        );
        assert!(clip["keep_tools"] == true && cut["keep_tools"] == true);
        assert_eq!(
            colour_call(&l, "I"),
            json!({"bodies": ["I"], "color": "#d32f2f"})
        );
        let r = inlay_reply(&l, "I", Some("A"));
        assert_eq!(
            (&r["relief"], &r["text"], &r["sketch"]),
            (&json!("inlay"), &json!("A"), &json!(null))
        );
    }

    #[test]
    fn sketch_planes() {
        let doc = json!({"sketches": [{"id": 2, "plane": {"origin": [1, 2, 3], "x_dir": [1, 0, 0], "y_dir": [0, 2, 0]}}, {"id": 4}]});
        assert_eq!(
            sketch_plane(&doc, 2),
            Some(([1.0, 2.0, 3.0], [0.0, 0.0, 1.0]))
        );
        assert_eq!(sketch_plane(&doc, 4), None);
        assert_eq!(sketch_plane(&json!(null), 2), None);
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
        assert_eq!(text_call("A", 5.0, "")["align"], json!("center"));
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
