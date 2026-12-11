//! Fit pocket: cuts a part (a servo, a battery holder, a phone dummy…) out of a holder with the
//! clearance the user calibrated, so the printed part fits. Pure and testable without the host.
//!
//! SolidCraft's Combine › Cut already grows the tool by an offset; this tool fills in the saved
//! clearance, keeps the part, and can open the pocket upwards (+Z) so the part drops in: a box
//! over the part's footprint, grown by the clearance, from `opening_from` above the part's bottom
//! to past the holder's top.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, t, tf};
use crate::split::Bbox;

const CLEARANCE: (f64, f64) = (0.0, 2.0);
/// The opening's box reaches this far past the holder's top, mm.
const OVERRUN: f64 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub holder: String,
    pub part: String,
    /// 0: the saved clearance, else the default.
    pub clearance: f64,
    pub keep_part: bool,
    pub round_edges: bool,
    pub opening: bool,
    /// Height above the part's bottom where the opening starts; `None`: half the part's height.
    pub opening_from: Option<f64>,
}

fn body(params: &Value, key: &'static str) -> Result<String, PlanError> {
    let pick = match params.get(key) {
        Some(Value::Array(a)) if a.len() == 1 => &a[0],
        Some(Value::Array(_)) | None | Some(Value::Null) => {
            return Err(field(key, "pick one body"));
        }
        Some(v) => v,
    };
    match pick {
        Value::String(name) => Some(name.as_str()),
        Value::Object(_) => match pick.get("type").and_then(Value::as_str) {
            Some("body") => pick.get("name").and_then(Value::as_str),
            Some("face") | Some("edge") => pick.get("body").and_then(Value::as_str),
            _ => None,
        },
        _ => None,
    }
    .filter(|n| !n.is_empty())
    .map(str::to_string)
    .ok_or_else(|| field(key, "pick bodies only"))
}

fn flag(params: &Value, key: &'static str, default: bool) -> Result<bool, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field(key, "must be true or false")),
    }
}

fn number(params: &Value, key: &'static str, range: (f64, f64)) -> Result<Option<f64>, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
            if n.is_finite() && n >= range.0 && n <= range.1 {
                Ok(Some(n))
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
    let r = Request {
        holder: body(params, "holder")?,
        part: body(params, "part")?,
        clearance: number(params, "clearance", CLEARANCE)?.unwrap_or(0.0),
        keep_part: flag(params, "keep_part", true)?,
        round_edges: flag(params, "round_edges", false)?,
        opening: flag(params, "opening", false)?,
        opening_from: number(params, "opening_from", (0.0, 10_000.0))?.filter(|h| *h > 0.0),
    };
    if r.holder == r.part {
        return Err(field("part", "must be another body than the holder"));
    }
    Ok(r)
}

/// The clearance to cut with and where it came from: typed, saved or default.
pub fn clearance(r: &Request, saved: Option<f64>) -> (f64, &'static str) {
    if r.clearance > 0.0 {
        (r.clearance, "typed")
    } else if let Some(s) = saved.filter(|s| s.is_finite() && *s > 0.0) {
        (s, "saved")
    } else {
        (crate::hinge::DEFAULT_CLEARANCE, "default")
    }
}

fn round(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r == 0.0 { 0.0 } else { r }
}

fn overlaps(a: &Bbox, b: &Bbox) -> bool {
    (0..3).all(|i| a.min[i] < b.max[i] && b.min[i] < a.max[i])
}

/// The two bodies' boxes; an error when one is missing or they do not overlap.
pub fn boxes(r: &Request, all: &[(String, Bbox)]) -> Result<(Bbox, Bbox), PlanError> {
    let find = |name: &str, key: &'static str| {
        all.iter()
            .find(|(n, _)| n == name)
            .map(|(_, b)| *b)
            .ok_or_else(|| field(key, tf("no body named `{0}` in the design", &[&name])))
    };
    let holder = find(&r.holder, "holder")?;
    let part = find(&r.part, "part")?;
    if !overlaps(&holder, &part) {
        return Err(field(
            "part",
            "does not reach into the holder: move it where the pocket goes",
        ));
    }
    Ok((holder, part))
}

/// The Combine call (the lib runs it as is).
pub fn combine_call(r: &Request, c: f64) -> Value {
    let mut call = json!({
        "target": r.holder,
        "tools": [r.part],
        "operation": "cut",
        "keep_tools": r.keep_part,
        "offset": round(c),
    });
    if r.round_edges {
        call["offset_edges"] = json!("round");
    }
    call
}

/// The opening's box, or `None` without an opening or when it would start above the holder.
pub fn opening_call(r: &Request, c: f64, holder: &Bbox, part: &Bbox) -> Option<Value> {
    if !r.opening {
        return None;
    }
    let height = part.max[2] - part.min[2];
    let from = r.opening_from.unwrap_or(height / 2.0);
    let z = part.min[2] + from;
    let top = holder.max[2] + OVERRUN;
    if z >= holder.max[2] {
        return None;
    }
    Some(json!({
        "corner": [round(part.min[0] - c), round(part.min[1] - c), round(z)],
        "length": round(part.max[0] - part.min[0] + 2.0 * c),
        "width": round(part.max[1] - part.min[1] + 2.0 * c),
        "height": round(top - z),
        "operation": "cut",
        "targets": [r.holder],
    }))
}

pub fn notes(r: &Request, enclosed: bool, source: &str) -> Vec<String> {
    let mut out = Vec::new();
    if source == "default" {
        out.push(t(
            "No clearance saved yet: 0.3 mm used. Print the tolerance test and save yours for a better fit.",
        ));
    }
    if enclosed {
        out.push(t(
            "The part is enclosed: print the holder in two halves (Split for printer) or turn on Opening, so the part can go in.",
        ));
    }
    if r.keep_part {
        out.push(t(
            "The part body is kept; hide it or leave it out of the export before printing.",
        ));
    }
    out
}

pub fn reply(
    r: &Request,
    c: f64,
    source: &str,
    opened: bool,
    enclosed: bool,
    removed: Option<f64>,
) -> Value {
    json!({
        "holder": r.holder,
        "part": r.part,
        "clearance": round(c),
        "clearance_from": source,
        "opening": opened,
        "removed_mm3": removed.map(|v| (v * 1000.0).round() / 1000.0),
        "notes": notes(r, enclosed, source),
    })
}

/// Whether the part lies inside the holder's box on every side but none is open: then nothing
/// lets it in. The pocket reaching any face of the holder's box counts as open.
pub fn enclosed(holder: &Bbox, part: &Bbox, c: f64) -> bool {
    (0..3).all(|i| part.min[i] - c > holder.min[i] && part.max[i] + c < holder.max[i])
}

/// The clearance field's hint in the dialog.
pub fn patches(saved: Option<f64>) -> Value {
    let hint = match saved {
        Some(c) => tf("0: the saved clearance, {0} mm.", &[&decimal(c, 2)]),
        None => tf(
            "0: {0} mm. Save your own with the tolerance test.",
            &[&decimal(crate::hinge::DEFAULT_CLEARANCE, 2)],
        ),
    };
    json!({ "clearance": { "hint": hint } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bb(min: [f64; 3], max: [f64; 3]) -> Bbox {
        Bbox { min, max }
    }

    #[test]
    fn requests() {
        let r = request(&json!({"holder": ["H"], "part": [{"type": "body", "name": "P"}]}))
            .expect("request");
        assert_eq!((r.holder.as_str(), r.part.as_str()), ("H", "P"));
        assert!(r.keep_part && !r.round_edges && !r.opening);
        assert_eq!((r.clearance, r.opening_from), (0.0, None));
        for p in [
            json!({"holder": ["H"]}),
            json!({"holder": ["H"], "part": ["H"]}),
            json!({"holder": ["H", "I"], "part": ["P"]}),
            json!({"holder": ["H"], "part": ["P"], "clearance": 3}),
            json!({"holder": ["H"], "part": ["P"], "opening": "yes"}),
            json!({"holder": [{"type": "sketch"}], "part": ["P"]}),
        ] {
            assert!(request(&p).is_err(), "{p}");
        }
    }

    #[test]
    fn clearance_and_calls() {
        let mut r = request(&json!({"holder": ["H"], "part": ["P"]})).expect("request");
        assert_eq!(clearance(&r, Some(0.2)), (0.2, "saved"));
        assert_eq!(clearance(&r, None), (0.3, "default"));
        r.clearance = 0.15;
        assert_eq!(clearance(&r, Some(0.2)), (0.15, "typed"));
        let c = combine_call(&r, 0.15);
        assert_eq!(c["offset"], 0.15);
        assert_eq!(c["keep_tools"], true);
        assert!(c.get("offset_edges").is_none());
        r.round_edges = true;
        assert_eq!(combine_call(&r, 0.15)["offset_edges"], "round");
    }

    #[test]
    fn boxes_and_opening() {
        let mut r =
            request(&json!({"holder": ["H"], "part": ["P"], "opening": true})).expect("request");
        let h = bb([0.0, 0.0, 0.0], [40.0, 30.0, 20.0]);
        let p = bb([10.0, 10.0, 8.0], [30.0, 20.0, 27.0]);
        let all = vec![("H".to_string(), h), ("P".to_string(), p)];
        assert!(boxes(&r, &all).is_ok());
        let far = vec![
            ("H".to_string(), h),
            ("P".to_string(), bb([50.0, 0.0, 0.0], [60.0, 10.0, 10.0])),
        ];
        assert!(boxes(&r, &far).is_err());
        assert!(boxes(&r, &all[..1]).is_err());
        // half of 19 above the bottom at 8: from 17.5 to 21
        let o = opening_call(&r, 0.2, &h, &p).expect("opening");
        assert_eq!(o["corner"], json!([9.8, 9.8, 17.5]));
        assert_eq!(
            (o["length"].as_f64(), o["width"].as_f64()),
            (Some(20.4), Some(10.4))
        );
        assert_eq!(o["height"], 3.5);
        r.opening_from = Some(15.0);
        assert!(opening_call(&r, 0.2, &h, &p).is_none());
        r.opening = false;
        assert!(opening_call(&r, 0.2, &h, &p).is_none());
        assert!(!enclosed(&h, &p, 0.2));
        assert!(enclosed(&h, &bb([5.0, 5.0, 5.0], [10.0, 10.0, 10.0]), 0.2));
    }

    #[test]
    fn replies_and_hints() {
        crate::i18n::set(crate::i18n::Lang::En);
        let r = request(&json!({"holder": ["H"], "part": ["P"]})).expect("request");
        let rep = reply(&r, 0.3, "default", false, true, Some(123.4567));
        assert_eq!(rep["removed_mm3"], 123.457);
        assert_eq!(rep["notes"].as_array().map(Vec::len), Some(3));
        assert_eq!(notes(&r, false, "saved").len(), 1);
        assert_eq!(
            patches(Some(0.2))["clearance"]["hint"],
            "0: the saved clearance, 0.2 mm."
        );
    }
}
