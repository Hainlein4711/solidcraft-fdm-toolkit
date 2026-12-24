//! Tolerance calibration: a printable test piece, saved clearances per printer and material, and
//! applying a saved clearance to mating faces. Pure and testable without the host.
//!
//! The test piece is a plate with one hole per clearance and a loose pin of the nominal diameter.
//! Hole `i` is marked with `i + 1` small dots on the top face. The user prints both, tries the
//! pin in each hole and saves the clearance of the first hole in which it slides.
//!
//! Clearance means the difference in diameter between hole and pin. Applying it moves the picked
//! faces into the material by half of it (`solid.offset_face` with a negative distance): a hole
//! grows, a pin or tab shrinks. With `parts: "both"` each side takes a quarter, so that a hole
//! and its pin picked together end with the whole clearance between them.
//!
//! Saved clearances belong to the printer profiles (see `profiles`). The functions here read them
//! as `{"active": "<profile>", "profiles": {"<profile>": <clearance mm>}}`.

use crate::i18n::{t, tf};
use serde_json::{Map, Value, json};

use crate::heat_set::{PlanError, field};

pub const PLATE: &str = "Tolerance plate";
pub const PIN: &str = "Tolerance pin";

/// Allowed ranges, as in the manifest.
const PIN_DIAMETER: (f64, f64) = (3.0, 30.0);
const FIRST: (f64, f64) = (0.0, 1.0);
const STEP: (f64, f64) = (0.02, 0.5);
const COUNT: (f64, f64) = (2.0, 8.0);
const THICKNESS: (f64, f64) = (2.0, 20.0);
const CLEARANCE: (f64, f64) = (0.0, 2.0);
const MAX_NAME: usize = 40;
const MAX_FACES: usize = 64;

/// Marking dots: diameter, spacing and depth in mm.
const DOT: f64 = 1.2;
const DOT_PITCH: f64 = 2.4;
const DOT_DEPTH: f64 = 0.6;
/// Wall between neighbouring holes and around the plate, in mm.
const WALL: f64 = 6.0;

/// The test piece as host calls. The cuts need the plate's real name as their target, which the
/// host gives when the box is made, so they come without `targets`.
#[derive(Debug, Clone, PartialEq)]
pub struct Coupon {
    pub plate: Value,
    pub cuts: Vec<Value>,
    pub pin: Value,
    /// One per hole: marks, hole diameter, clearance.
    pub holes: Vec<Value>,
}

/// A number parameter in `range`, or `default` when missing.
pub fn number(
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

/// Rounds to 1 µm so that sums like 0.1 + 0.2 read as 0.3.
pub fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Where the test piece goes: 10 mm to the +X side of every body already in the design, so that
/// it never overlaps the user's part. `max_x` is the largest X of the design's bounding boxes.
pub fn origin(max_x: Option<f64>) -> f64 {
    max_x
        .filter(|x| x.is_finite())
        .map_or(0.0, |x| round(x + 10.0))
}

/// The `step` and `count` parameters of a test plate.
pub fn steps(params: &Value) -> Result<(f64, usize), PlanError> {
    let step = number(params, "step", 0.1, STEP)?;
    let count = number(params, "count", 5.0, COUNT)?;
    if count.fract() != 0.0 {
        return Err(field("count", "must be a whole number"));
    }
    Ok((step, count as usize))
}

/// Where a test plate's holes and marking dots go: one row of holes along X, each with its dots
/// behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pitch: f64,
    count: usize,
    at: f64,
}

impl Layout {
    /// For `count` holes, the widest `widest` mm across, starting at X = `at`.
    pub fn new(widest: f64, count: usize, at: f64) -> Layout {
        Layout {
            pitch: (widest + WALL).max(DOT_PITCH * count as f64 + 2.0),
            count,
            at,
        }
    }

    /// The `solid.box` call.
    pub fn plate(&self, height: f64, name: &str) -> Value {
        json!({
            "length": round(self.pitch * self.count as f64),
            "width": round(self.pitch + 5.0),
            "height": height,
            "corner": [self.at, 0, 0],
            "body_name": name,
            "name": name,
        })
    }

    /// The middle of hole `i`.
    pub fn hole(&self, i: usize) -> [f64; 2] {
        [
            round(self.at + self.pitch / 2.0 + self.pitch * i as f64),
            round(self.pitch / 2.0),
        ]
    }

    /// The `i + 1` dots of hole `i`, cut into the top at Z = `top`.
    pub fn dots(&self, i: usize, top: f64) -> Vec<Value> {
        let start = self.hole(i)[0] - DOT_PITCH * i as f64 / 2.0;
        (0..=i)
            .map(|k| {
                json!({
                    "base": [round(start + DOT_PITCH * k as f64), round(self.pitch + 1.0), round(top - DOT_DEPTH)],
                    "diameter": DOT,
                    "height": 1.0,
                    "operation": "cut",
                })
            })
            .collect()
    }
}

/// The test piece for `tolerance-test`, starting at X = `at`.
pub fn coupon(params: &Value, at: f64) -> Result<Coupon, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let d = number(params, "pin_diameter", 8.0, PIN_DIAMETER)?;
    let first = number(params, "first_clearance", 0.1, FIRST)?;
    let (step, count) = steps(params)?;
    let thickness = number(params, "thickness", 5.0, THICKNESS)?;
    let last = round(first + step * (count - 1) as f64);
    if last > CLEARANCE.1 {
        return Err(field(
            "step",
            tf(
                "the last hole would have {0} mm clearance; at most {1} mm",
                &[&last, &CLEARANCE.1],
            ),
        ));
    }
    let layout = Layout::new(d + last, count, at);
    let mut cuts = Vec::new();
    let mut holes = Vec::with_capacity(count);
    for i in 0..count {
        let clearance = round(first + step * i as f64);
        let diameter = round(d + clearance);
        let [x, y] = layout.hole(i);
        cuts.push(json!({
            "base": [x, y, -1.0],
            "diameter": diameter,
            "height": thickness + 2.0,
            "operation": "cut",
        }));
        cuts.extend(layout.dots(i, thickness));
        holes.push(json!({ "marks": i + 1, "hole_diameter": diameter, "clearance": clearance }));
    }
    let pin = json!({
        "base": [layout.hole(0)[0], round(-(d / 2.0 + 5.0)), 0],
        "diameter": d,
        "height": thickness + 5.0,
        "body_name": PIN,
        "name": "Tolerance pin",
    });
    Ok(Coupon {
        plate: layout.plate(thickness, PLATE),
        cuts,
        pin,
        holes,
    })
}

/// The reply of `tolerance-test`, with the bodies' real names.
pub fn coupon_reply(c: &Coupon, plate: &str, pin: &str) -> Value {
    json!({
        "plate": plate,
        "pin": pin,
        "holes": c.holes,
        "next": t("Print plate and pin, try the pin in each hole (hole 1 has one dot) and save the clearance of the first hole it slides in with Save test result."),
    })
}

/// The saved clearances, cleaned: only finite numbers in range.
pub fn profiles(stored: &Value) -> Map<String, Value> {
    stored
        .get("profiles")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter(|(k, v)| {
                    !k.is_empty()
                        && k.chars().count() <= MAX_NAME
                        && v.as_f64().is_some_and(|c| {
                            c.is_finite() && (CLEARANCE.0..=CLEARANCE.1).contains(&c)
                        })
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// The active profile's name, when it has a saved clearance.
pub fn active(stored: &Value) -> Option<String> {
    let name = stored.get("active").and_then(Value::as_str)?;
    profiles(stored)
        .contains_key(name)
        .then(|| name.to_string())
}

/// The active profile's saved clearance.
pub fn active_clearance(stored: &Value) -> Option<f64> {
    let name = active(stored)?;
    profiles(stored).get(&name).and_then(Value::as_f64)
}

fn name_param(params: &Value) -> Result<Option<String>, PlanError> {
    match params.get("profile") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let s = s.trim();
            if s.is_empty() {
                Ok(None)
            } else if s.chars().count() > MAX_NAME {
                Err(field("profile", tf("at most {0} characters", &[&MAX_NAME])))
            } else {
                Ok(Some(s.to_string()))
            }
        }
        Some(_) => Err(field("profile", "must be text")),
    }
}

/// A checked `tolerance-save` call, without the profile's name.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Save {
    pub clearance: f64,
    pub make_active: bool,
}

/// The parameters of `tolerance-save`; `profiles::Store::save_clearance` stores them.
pub fn save_request(params: &Value) -> Result<Save, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let clearance = match params.get("clearance") {
        None | Some(Value::Null) => {
            return Err(field("clearance", "enter the clearance that fitted"));
        }
        Some(_) => round(number(params, "clearance", 0.0, CLEARANCE)?),
    };
    Ok(Save {
        clearance,
        make_active: make_active(params)?,
    })
}

/// The `make_active` parameter, on by default.
pub fn make_active(params: &Value) -> Result<bool, PlanError> {
    match params.get("make_active") {
        None | Some(Value::Null) => Ok(true),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(field("make_active", "must be true or false")),
    }
}

/// Dialog patches for `apply-clearance`: a hint naming the active profile and its clearance.
pub fn apply_patches(stored: &Value) -> Value {
    let hint = match active(stored) {
        Some(a) => {
            let c = profiles(stored)
                .get(&a)
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            tf("Empty: the active profile, {0} ({1} mm).", &[&a, &c])
        }
        None => t(
            "No clearance saved yet: print the tolerance test and save one, or enter a clearance below.",
        ),
    };
    // The profiles with a clearance to choose from; without any, the field stays a text box.
    let choices: Vec<Value> = std::iter::once(json!({ "const": "", "title": t("Active profile") }))
        .chain(profiles(stored).keys().map(|n| json!({ "const": n, "title": n })))
        .collect();
    let choices = if choices.len() > 1 { choices } else { Vec::new() };
    json!({ "profile": { "hint": hint, "choices": choices } })
}

/// `apply-clearance`: the `solid.offset_face` calls, one per body in the order first picked (none
/// for a zero clearance), and the reply. One call cannot move faces of several bodies.
pub fn apply(params: &Value, stored: &Value) -> Result<(Vec<Value>, Value), PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let faces = params
        .get("faces")
        .and_then(Value::as_array)
        .ok_or_else(|| field("faces", "pick at least one face"))?;
    if faces.is_empty() {
        return Err(field("faces", "pick at least one face"));
    }
    if faces.len() > MAX_FACES {
        return Err(field(
            "faces",
            tf("at most {0} faces at once", &[&MAX_FACES]),
        ));
    }
    // (body or none, points on its faces)
    let mut groups: Vec<(Option<String>, Vec<Value>)> = Vec::new();
    for pick in faces {
        if pick.get("type").and_then(Value::as_str) != Some("face") {
            return Err(field("faces", "pick faces only"));
        }
        let point = pick
            .get("point")
            .and_then(Value::as_array)
            .filter(|p| p.len() == 3 && p.iter().all(|c| c.as_f64().is_some_and(f64::is_finite)))
            .ok_or_else(|| field("faces", "the selection has no valid point"))?;
        let body = pick.get("body").and_then(Value::as_str).map(str::to_string);
        match groups.iter_mut().find(|(b, _)| *b == body) {
            Some((_, points)) => points.push(Value::Array(point.clone())),
            None => groups.push((body, vec![Value::Array(point.clone())])),
        }
    }
    let both = match params.get("parts").filter(|v| !v.is_null()) {
        None => false,
        Some(Value::String(s)) if s == "one" => false,
        Some(Value::String(s)) if s == "both" => true,
        Some(_) => return Err(field("parts", "must be `one` or `both`")),
    };
    let typed = number(params, "clearance", 0.0, CLEARANCE)?;
    let all = profiles(stored);
    let (clearance, profile) = if typed > 0.0 {
        (round(typed), None)
    } else {
        let name = match name_param(params)? {
            Some(n) => n,
            None => active(stored).ok_or_else(|| {
                field("clearance", "no clearance saved yet: print the tolerance test and save one, or enter a clearance")
            })?,
        };
        let c = all
            .get(&name)
            .and_then(Value::as_f64)
            .ok_or_else(|| field("profile", tf("no clearance saved for `{0}`", &[&name])))?;
        (c, Some(name))
    };
    let offset = round(-clearance / if both { 4.0 } else { 2.0 });
    let calls = if offset == 0.0 {
        Vec::new()
    } else {
        groups
            .into_iter()
            .map(|(body, points)| {
                let mut call = json!({ "faces": points, "distance": offset });
                if let Some(b) = body {
                    call["body"] = json!(b);
                }
                call
            })
            .collect()
    };
    let reply = json!({
        "faces": faces.len(),
        "clearance": clearance,
        "profile": profile,
        "parts": if both { "both" } else { "one" },
        "offset_mm": offset,
    });
    Ok((calls, reply))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(x: f64) -> Value {
        json!({"type": "face", "body": "Block", "index": 4, "point": [x, 10.0, 2.5]})
    }

    #[test]
    fn default_coupon() {
        let c = coupon(&json!({}), 0.0).expect("coupon");
        // pitch = 8 + 0.5 + 6 = 14.5
        assert_eq!(c.plate["length"], json!(72.5));
        assert_eq!(c.plate["width"], json!(19.5));
        assert_eq!(c.plate["height"], json!(5.0));
        // 5 holes and 1 + 2 + 3 + 4 + 5 dots
        assert_eq!(c.cuts.len(), 5 + 15);
        assert_eq!(
            c.holes[0],
            json!({"marks": 1, "hole_diameter": 8.1, "clearance": 0.1})
        );
        assert_eq!(c.holes[2]["clearance"], json!(0.3));
        assert_eq!(
            c.holes[4],
            json!({"marks": 5, "hole_diameter": 8.5, "clearance": 0.5})
        );
        assert_eq!(c.cuts[0]["base"], json!([7.25, 7.25, -1.0]));
        assert_eq!(c.pin["diameter"], json!(8.0));
        assert_eq!(c.pin["height"], json!(10.0));
        assert_eq!(c.pin["base"], json!([7.25, -9.0, 0]));
        let reply = coupon_reply(&c, "Tolerance plate (2)", PIN);
        assert_eq!(reply["plate"], json!("Tolerance plate (2)"));
        assert_eq!(reply["holes"].as_array().map(Vec::len), Some(5));
    }

    #[test]
    fn coupon_beside_the_design() {
        assert_eq!(origin(None), 0.0);
        assert_eq!(origin(Some(20.0)), 30.0);
        let c = coupon(&json!({}), 30.0).expect("coupon");
        assert_eq!(c.plate["corner"], json!([30.0, 0, 0]));
        assert_eq!(c.cuts[0]["base"], json!([37.25, 7.25, -1.0]));
        assert_eq!(c.cuts[1]["base"][0], json!(37.25));
        assert_eq!(c.pin["base"], json!([37.25, -9.0, 0]));
    }

    #[test]
    fn dots_fit_between_small_holes() {
        let c = coupon(&json!({"pin_diameter": 3, "count": 8, "step": 0.05}), 0.0).expect("coupon");
        // pitch from the dots: 2.4 * 8 + 2 = 21.2
        assert_eq!(c.plate["length"], json!(169.6));
        let last = c.cuts.last().expect("dot");
        assert_eq!(last["base"][0], json!(round(21.2 * 7.5 + 2.4 * 3.5)));
    }

    #[test]
    fn coupon_refuses_bad_input() {
        for p in [
            json!(null),
            json!({"pin_diameter": 2}),
            json!({"count": 2.5}),
            json!({"count": 9}),
            json!({"step": "x"}),
            json!({"first_clearance": 1, "step": 0.5, "count": 8}),
            json!({"thickness": 1e300}),
        ] {
            assert!(coupon(&p, 0.0).is_err(), "{p}");
        }
    }

    #[test]
    fn save_request_is_checked() {
        assert_eq!(
            save_request(&json!({"clearance": 0.25})),
            Ok(Save { clearance: 0.25, make_active: true })
        );
        for p in [
            json!(null),
            json!({}),
            json!({"clearance": 3}),
            json!({"clearance": 0.2, "make_active": "yes"}),
        ] {
            assert!(save_request(&p).is_err(), "{p}");
        }
    }

    #[test]
    fn apply_uses_the_active_or_named_profile() {
        let stored = json!({"active": "PLA Mk3", "profiles": {"PLA Mk3": 0.25, "PETG": 0.3}});
        let (call, reply) =
            apply(&json!({"faces": [pick(1.0), pick(2.0)]}), &stored).expect("apply");
        assert_eq!(
            call,
            vec![
                json!({"body": "Block", "faces": [[1.0, 10.0, 2.5], [2.0, 10.0, 2.5]], "distance": -0.125})
            ]
        );
        assert_eq!(reply["profile"], json!("PLA Mk3"));
        let (call, _) = apply(
            &json!({"faces": [pick(1.0)], "profile": "PETG", "parts": "both"}),
            &stored,
        )
        .expect("apply");
        assert_eq!(call[0]["distance"], json!(-0.075));
    }

    #[test]
    fn one_call_per_body() {
        let other = json!({"type": "face", "body": "Pin", "point": [0.0, 0.0, 1.0]});
        let bare = json!({"type": "face", "point": [5.0, 0.0, 1.0]});
        let p = json!({"faces": [pick(1.0), other, pick(2.0), bare], "clearance": 0.2});
        let (calls, reply) = apply(&p, &json!({})).expect("apply");
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0]["faces"].as_array().map(Vec::len), Some(2));
        assert_eq!(calls[1]["body"], json!("Pin"));
        assert_eq!(calls[2].get("body"), None);
        assert_eq!(reply["faces"], json!(4));
    }

    #[test]
    fn typed_clearance_wins() {
        let (call, reply) =
            apply(&json!({"faces": [pick(1.0)], "clearance": 0.4}), &json!({})).expect("apply");
        assert_eq!(call[0]["distance"], json!(-0.2));
        assert_eq!(reply["profile"], Value::Null);
    }

    #[test]
    fn zero_clearance_changes_nothing() {
        let stored = json!({"active": "a", "profiles": {"a": 0.0}});
        let (calls, reply) = apply(&json!({"faces": [pick(1.0)]}), &stored).expect("apply");
        assert!(calls.is_empty());
        assert_eq!(reply["offset_mm"], json!(0.0));
    }

    #[test]
    fn apply_refuses_bad_input() {
        let stored = json!({"active": "a", "profiles": {"a": 0.2}});
        for p in [
            json!({}),
            json!({"faces": []}),
            json!({"faces": [{"type": "edge", "point": [0, 0, 0]}]}),
            json!({"faces": [pick(0.0)], "parts": "three"}),
            json!({"faces": [pick(0.0)], "profile": "missing"}),
            json!({"faces": [pick(0.0)], "profile": 3}),
            json!({"faces": [pick(0.0)], "clearance": 5}),
        ] {
            assert!(apply(&p, &stored).is_err(), "{p}");
        }
        assert!(apply(&json!({"faces": [pick(0.0)]}), &json!({})).is_err());
    }

    #[test]
    fn broken_storage_is_ignored() {
        let stored = json!({"active": "x", "profiles": {"x": "a", "y": 9, "": 0.1}});
        assert_eq!(active(&stored), None);
        assert_eq!(active_clearance(&stored), None);
    }

    #[test]
    fn dialog_patches() {
        let stored = json!({"active": "PLA", "profiles": {"PLA": 0.2, "PETG": 0.3}});
        assert_eq!(
            apply_patches(&stored),
            json!({"profile": {
                "hint": "Empty: the active profile, PLA (0.2 mm).",
                "choices": [
                    {"const": "", "title": "Active profile"},
                    {"const": "PETG", "title": "PETG"},
                    {"const": "PLA", "title": "PLA"},
                ],
            }})
        );
        assert_eq!(apply_patches(&json!({}))["profile"]["choices"], json!([]));
    }
}
