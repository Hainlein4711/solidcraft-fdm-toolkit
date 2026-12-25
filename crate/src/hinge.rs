//! Print-in-place hinge: two leaves joined by interleaved knuckles around a pin, printed in one
//! go and moving straight off the plate. Pure and testable without the host.
//!
//! The hinge axis runs along X at the knuckles' radius above the plate, so the knuckles rest on
//! it. Leaf A lies on +Y, leaf B on -Y, both `thickness` high. The knuckles alternate A, B, A, …
//! (an odd count, so A holds the pin at both ends) with `clearance` between them along the axis.
//! The pin belongs to A and runs the whole length; B's knuckles are bored `clearance` larger.
//! Around the other leaf's knuckles each leaf is cut back to the knuckle radius plus `clearance`.
//! So the two bodies are `clearance` apart everywhere, which the entry measures afterwards.
//!
//! The clearance is the one typed, else the one saved with the tolerance calibration, else
//! 0.3 mm.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, t, tf};

pub const DEFAULT_CLEARANCE: f64 = 0.3;
const CLEARANCE: (f64, f64) = (0.1, 1.0);
const LENGTH: (f64, f64) = (6.0, 300.0);
const KNUCKLES: (f64, f64) = (3.0, 15.0);
const DIAMETER: (f64, f64) = (3.0, 40.0);
const PIN: (f64, f64) = (1.0, 30.0);
const WIDTH: (f64, f64) = (3.0, 200.0);
const THICKNESS: (f64, f64) = (0.8, 20.0);
/// The thinnest knuckle wall around the bore, in mm.
const MIN_WALL: f64 = 0.8;
/// The shortest knuckle, in mm.
const MIN_KNUCKLE: f64 = 2.0;
/// How far the leaf edge must reach beyond the cut around the other knuckles, in mm.
const MIN_LEAF: f64 = 1.0;
/// Cuts run this far past the hinge's ends so no sliver stays, in mm.
const OVERRUN: f64 = 1.0;

/// Which leaf a step makes or works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaf {
    A,
    B,
}

/// One host command. `creates` names the leaf a new body is; `target` the leaf a join or cut
/// works on (the entry fills in the body's actual name).
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub command: &'static str,
    pub params: Value,
    pub creates: Option<Leaf>,
    pub target: Option<Leaf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hinge {
    pub steps: Vec<Step>,
    pub clearance: f64,
    /// `typed`, `saved` or `default`.
    pub source: &'static str,
    pub knuckles: usize,
    pub knuckle_length: f64,
}

pub const LEAF_A: &str = "Hinge leaf A";
pub const LEAF_B: &str = "Hinge leaf B";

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

fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// The hinge for `params`, starting at X = `at`. `saved` is the saved clearance, if any.
pub fn plan(params: &Value, at: f64, saved: Option<f64>) -> Result<Hinge, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let length = number(params, "length", 30.0, LENGTH)?;
    let count = number(params, "knuckles", 5.0, KNUCKLES)?;
    if count.fract() != 0.0 || (count as usize).is_multiple_of(2) {
        return Err(field("knuckles", "must be an odd whole number"));
    }
    let n = count as usize;
    let d = number(params, "diameter", 8.0, DIAMETER)?;
    let pin = number(params, "pin_diameter", 3.5, PIN)?;
    let width = number(params, "leaf_width", 15.0, WIDTH)?;
    let thickness = number(params, "thickness", 3.0, THICKNESS)?;
    let typed = number(params, "clearance", 0.0, (0.0, CLEARANCE.1))?;
    let (c, source) = if typed > 0.0 {
        (typed, "typed")
    } else if let Some(s) = saved.filter(|s| s.is_finite() && *s > 0.0) {
        (s, "saved")
    } else {
        (DEFAULT_CLEARANCE, "default")
    };
    if !(CLEARANCE.0..=CLEARANCE.1).contains(&c) {
        return Err(field(
            "clearance",
            tf("must be between {0} and {1}", &[&CLEARANCE.0, &CLEARANCE.1]),
        ));
    }
    let r = d / 2.0;
    let rp = pin / 2.0;
    if rp + c + MIN_WALL > r {
        return Err(field(
            "pin_diameter",
            tf(
                "at most {0} mm for this knuckle diameter and clearance",
                &[&decimal(2.0 * (r - c - MIN_WALL), 2)],
            ),
        ));
    }
    if thickness > r {
        return Err(field(
            "thickness",
            tf(
                "at most half the knuckle diameter ({0} mm)",
                &[&decimal(r, 2)],
            ),
        ));
    }
    if width < r + c + MIN_LEAF {
        return Err(field(
            "leaf_width",
            tf(
                "at least {0} mm for this knuckle diameter",
                &[&decimal(r + c + MIN_LEAF, 2)],
            ),
        ));
    }
    let seg = (length - (n - 1) as f64 * c) / n as f64;
    if seg < MIN_KNUCKLE {
        return Err(field(
            "knuckles",
            tf(
                "too many for this length: each knuckle would be {0} mm",
                &[&decimal(seg, 2)],
            ),
        ));
    }
    let ranges: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let x0 = at + i as f64 * (seg + c);
            (round(x0), round(x0 + seg))
        })
        .collect();
    let end = round(at + length);
    let cyl = |x0: f64, x1: f64, radius: f64, op: &str, leaf: Leaf| Step {
        command: "solid.cylinder",
        params: json!({
            "base": [x0, 0.0, r],
            "axis": "X",
            "radius": round(radius),
            "height": round(x1 - x0),
            "operation": op,
            "name": "Print-in-place hinge",
        }),
        creates: None,
        target: Some(leaf),
    };
    let leaf = |y: f64, name: &str, which: Leaf| Step {
        command: "solid.box",
        params: json!({
            "corner": [at, y, 0.0],
            "length": length,
            "width": width,
            "height": thickness,
            "operation": "new_body",
            "body_name": name,
            "name": "Print-in-place hinge",
        }),
        creates: Some(which),
        target: None,
    };
    let mut steps = vec![leaf(0.0, LEAF_A, Leaf::A), leaf(-width, LEAF_B, Leaf::B)];
    let own = |i: usize| {
        if i.is_multiple_of(2) {
            Leaf::A
        } else {
            Leaf::B
        }
    };
    // Each leaf gives way around the other's knuckles, the gaps beside them included.
    for (i, (x0, x1)) in ranges.iter().enumerate() {
        let other = if own(i) == Leaf::A { Leaf::B } else { Leaf::A };
        let lo = if i == 0 { at - OVERRUN } else { x0 - c };
        let hi = if i == n - 1 { end + OVERRUN } else { x1 + c };
        steps.push(cyl(round(lo), round(hi), r + c, "cut", other));
    }
    for (i, (x0, x1)) in ranges.iter().enumerate() {
        steps.push(cyl(*x0, *x1, r, "join", own(i)));
    }
    steps.push(cyl(at, end, rp, "join", Leaf::A));
    steps.push(cyl(
        round(at - OVERRUN),
        round(end + OVERRUN),
        rp + c,
        "cut",
        Leaf::B,
    ));
    Ok(Hinge {
        steps,
        clearance: c,
        source,
        knuckles: n,
        knuckle_length: round(seg),
    })
}

/// The dialog's hint on the clearance field.
pub fn patches(saved: Option<f64>, fallback: f64) -> Value {
    let hint = match saved {
        Some(c) => tf("0: the saved clearance, {0} mm.", &[&decimal(c, 2)]),
        None => tf(
            "0: {0} mm. Save your own with the tolerance test.",
            &[&decimal(fallback, 2)],
        ),
    };
    json!({ "clearance": { "hint": hint } })
}

/// The reply. `measured` is the smallest gap between the leaves as the host measured it.
pub fn reply(h: &Hinge, a: &str, b: &str, measured: Option<f64>) -> Value {
    let note = match measured {
        Some(g) if g + 1e-6 < h.clearance => Some(tf(
            "the leaves are only {0} mm apart: check the hinge before printing",
            &[&decimal(g, 3)],
        )),
        Some(_) => None,
        None => Some(t("the gap between the leaves could not be measured")),
    };
    json!({
        "leaves": [a, b],
        "clearance": h.clearance,
        "clearance_from": h.source,
        "knuckles": h.knuckles,
        "knuckle_length": h.knuckle_length,
        "measured_gap": measured.map(|g| (g * 1e4).round() / 1e4),
        "note": note,
        "next": t("Print it lying as built, knuckles on the plate, without supports. Break it loose by bending the leaves once."),
    })
}

/// The smallest distance between `a` and `b` in an `inspect.clearance` reply (asked with
/// `nearest: 1`); 0 when they overlap.
pub fn measured_gap(reply: &Value, a: &str, b: &str) -> Option<f64> {
    let overlaps = reply
        .get("overlaps")
        .and_then(Value::as_array)
        .is_some_and(|o| !o.is_empty());
    if overlaps {
        return Some(0.0);
    }
    reply
        .get("nearest")?
        .get(a)?
        .as_array()?
        .iter()
        .find(|n| n.get("body").and_then(Value::as_str) == Some(b))?
        .get("distance_mm")?
        .as_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hinge() {
        let h = plan(&json!({}), 0.0, None).expect("hinge");
        assert_eq!((h.clearance, h.source, h.knuckles), (0.3, "default", 5));
        assert_eq!(h.knuckle_length, 5.76);
        // 2 leaves, 5 cuts, 5 knuckles, pin, bore
        assert_eq!(h.steps.len(), 14);
        assert_eq!(h.steps[0].creates, Some(Leaf::A));
        assert_eq!(h.steps[1].params["corner"], json!([0.0, -15.0, 0.0]));
        // the first cut frees leaf B around A's first knuckle, past the hinge's start
        assert_eq!(h.steps[2].target, Some(Leaf::B));
        assert_eq!(h.steps[2].params["base"], json!([-1.0, 0.0, 4.0]));
        assert_eq!(h.steps[2].params["height"], json!(7.06));
        assert_eq!(h.steps[2].params["radius"], json!(4.3));
        // the second knuckle is B's: leaf A gives way from the gap before it to the gap after
        assert_eq!(h.steps[3].target, Some(Leaf::A));
        assert_eq!(h.steps[3].params["base"], json!([5.76, 0.0, 4.0]));
        assert_eq!(h.steps[3].params["height"], json!(6.36));
        // the bore is the pin plus the clearance
        let bore = &h.steps[13];
        assert_eq!(
            (bore.target, bore.params["radius"].clone()),
            (Some(Leaf::B), json!(2.05))
        );
    }

    #[test]
    fn clearance_typed_saved_or_default() {
        assert_eq!(
            plan(&json!({"clearance": 0.4}), 0.0, Some(0.2)).map(|h| (h.clearance, h.source)),
            Ok((0.4, "typed"))
        );
        assert_eq!(
            plan(&json!({"clearance": 0}), 0.0, Some(0.2)).map(|h| (h.clearance, h.source)),
            Ok((0.2, "saved"))
        );
        assert_eq!(plan(&json!({}), 0.0, None).map(|h| h.source), Ok("default"));
    }

    #[test]
    fn starts_beside_the_design() {
        let h = plan(&json!({}), 50.0, None).expect("hinge");
        assert_eq!(h.steps[0].params["corner"], json!([50.0, 0.0, 0.0]));
        assert_eq!(h.steps[12].params["base"], json!([50.0, 0.0, 4.0]));
    }

    #[test]
    fn refuses_what_cannot_print() {
        for p in [
            json!({"knuckles": 4}),
            json!({"knuckles": 3.5}),
            json!({"pin_diameter": 6}),
            json!({"thickness": 5}),
            json!({"leaf_width": 4}),
            json!({"length": 10, "knuckles": 15}),
            json!({"clearance": 2}),
            json!({"length": "x"}),
            json!([]),
        ] {
            assert!(plan(&p, 0.0, None).is_err(), "{p}");
        }
    }

    #[test]
    fn replies_and_hints() {
        let h = plan(&json!({}), 0.0, None).expect("hinge");
        let ok = reply(&h, "A", "B", Some(0.29999999));
        assert_eq!(ok["note"], Value::Null);
        assert_eq!(ok["measured_gap"], json!(0.3));
        assert!(reply(&h, "A", "B", Some(0.1))["note"].is_string());
        assert!(reply(&h, "A", "B", None)["note"].is_string());
        assert_eq!(
            patches(Some(0.25), DEFAULT_CLEARANCE)["clearance"]["hint"],
            json!("0: the saved clearance, 0.25 mm.")
        );
        let cl = json!({"overlaps": [], "nearest": {"A": [{"body": "B", "distance_mm": 0.3}]}});
        assert_eq!(measured_gap(&cl, "A", "B"), Some(0.3));
        assert_eq!(
            measured_gap(&json!({"overlaps": [{}]}), "A", "B"),
            Some(0.0)
        );
        assert_eq!(measured_gap(&json!({}), "A", "B"), None);
    }
}
