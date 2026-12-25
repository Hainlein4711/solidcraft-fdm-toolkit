//! Heat-set insert holes: pure planning without host calls, so it can be tested natively.
//!
//! The user's own dimensions per size live in the plugin's user storage under the key `sizes` as
//! `{"M3": {"hole_diameter": 4.1, "insert_length": 5.7, "depth_reserve": 1, "chamfer": 0.5}, …}`.
//! Invalid stored values are ignored; the table value applies instead.

use crate::i18n::{decimal, t, tf};
use serde_json::{Map, Value, json};

/// Hole diameter per thread size in mm (starting values).
///
/// Source M3 to M6: Accu, "Threaded insert hole size charts for 3D printing", heat-set table
/// (pilot hole, tolerance -0/+0.1 mm). M2: the same page gives 3.0 to 3.2 mm; 3.2 mm chosen.
/// Other makers differ: check against your insert's data sheet before printing.
pub const SIZES: &[(&str, f64)] = &[
    ("M2", 3.2),
    ("M2.5", 3.5),
    ("M3", 4.0),
    ("M3.5", 4.8),
    ("M4", 5.6),
    ("M5", 6.4),
    ("M6", 8.0),
    ("M8", 10.0),
];

/// Metric medium-fit screw clearance hole diameter (ISO 273) in mm.
pub fn screw_clearance_diameter(size: &str, fallback_ref: f64) -> f64 {
    match size {
        "M2" => 2.2,
        "M2.5" => 2.7,
        "M3" => 3.2,
        "M3.5" => 3.7,
        "M4" => 4.3,
        "M5" => 5.3,
        "M6" => 6.4,
        "M8" => 8.4,
        _ => ((fallback_ref * 0.8).max(1.0) * 10.0).round() / 10.0,
    }
}

/// The size without a table value: its diameter comes from the user.
pub const CUSTOM: &str = "custom";
pub const DEFAULT_SIZE: &str = "M3";
/// Placeholder until the user has saved their own length.
pub const DEFAULT_INSERT_LENGTH: f64 = 6.0;
pub const DEFAULT_DEPTH_RESERVE: f64 = 1.0;
pub const DEFAULT_CHAMFER: f64 = 0.5;

/// Allowed ranges, as in the manifest.
const DIAMETER: (f64, f64) = (1.0, 50.0);
const LENGTH: (f64, f64) = (1.0, 60.0);
const RESERVE: (f64, f64) = (0.0, 20.0);
const CHAMFER: (f64, f64) = (0.0, 5.0);
const THROUGH_DEPTH: (f64, f64) = (0.0, 200.0);

#[derive(Debug, PartialEq)]
pub enum PlanError {
    Field { field: &'static str, reason: String },
}

/// An input error; the reason is translated when it is a known English text.
pub(crate) fn field(field: &'static str, reason: impl Into<String>) -> PlanError {
    PlanError::Field {
        field,
        reason: t(&reason.into()),
    }
}

/// The dimensions of a size and where they come from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dims {
    /// `None` for a custom size without a saved diameter.
    pub diameter: Option<f64>,
    pub length: f64,
    pub reserve: f64,
    pub chamfer: f64,
    /// Whether the user's own saved values are involved.
    pub stored: bool,
}

fn in_range(n: f64, (min, max): (f64, f64)) -> bool {
    n.is_finite() && n >= min && n <= max
}

/// A stored value, if it is valid.
fn stored_number(entry: Option<&Value>, key: &str, range: (f64, f64)) -> Option<f64> {
    entry?.get(key)?.as_f64().filter(|n| in_range(*n, range))
}

/// Whether `size` is a known size.
pub fn known_size(size: &str) -> bool {
    size == CUSTOM || SIZES.iter().any(|(s, _)| *s == size)
}

/// The default dimensions of a size: saved values before table values.
pub fn defaults(size: &str, stored: &Value) -> Dims {
    let entry = stored.get(size).filter(|e| e.is_object());
    let table = SIZES.iter().find(|(s, _)| *s == size).map(|(_, d)| *d);
    let diameter = stored_number(entry, "hole_diameter", DIAMETER);
    let length = stored_number(entry, "insert_length", LENGTH);
    let reserve = stored_number(entry, "depth_reserve", RESERVE);
    let chamfer = stored_number(entry, "chamfer", CHAMFER);
    let stored = diameter.is_some() || length.is_some() || reserve.is_some() || chamfer.is_some();
    Dims {
        diameter: diameter.or(table),
        length: length.unwrap_or(DEFAULT_INSERT_LENGTH),
        reserve: reserve.unwrap_or(DEFAULT_DEPTH_RESERVE),
        chamfer: chamfer.unwrap_or(DEFAULT_CHAMFER),
        stored,
    }
}

fn number(params: &Value, key: &'static str, range: (f64, f64)) -> Result<Option<f64>, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
            if !in_range(n, range) {
                return Err(field(
                    key,
                    tf("must be between {0} and {1}", &[&range.0, &range.1]),
                ));
            }
            Ok(Some(n))
        }
    }
}

fn size_param(params: &Value) -> Result<&str, PlanError> {
    let size = match params.get("size") {
        None | Some(Value::Null) => DEFAULT_SIZE,
        Some(v) => v.as_str().ok_or_else(|| field("size", "must be text"))?,
    };
    if !known_size(size) {
        return Err(field("size", tf("unknown size `{0}`", &[&size])));
    }
    Ok(size)
}

/// Gives a `solid.hole` call the 45° chamfer at its mouth, when there is one.
pub fn add_chamfer(call: &mut Value, diameter: f64, chamfer: f64) {
    if chamfer > 0.0 {
        call["type"] = json!("countersink");
        call["cs_diameter"] = json!(diameter + 2.0 * chamfer);
        call["cs_angle"] = json!(90.0);
    }
}

#[derive(Debug)]
pub struct Plan {
    /// Parameters per `solid.hole` call, one per picked point.
    pub calls: Vec<Value>,
    /// The entry's reply.
    pub reply: Value,
    /// The new saved dimensions, if they are to be saved as default.
    pub save: Option<Value>,
}

/// Plans the holes from the entry parameters and the saved dimensions.
pub fn plan(params: &Value, stored: &Value) -> Result<Plan, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let size = size_param(params)?;
    let base = defaults(size, stored);
    // 0 for the diameter means: the size's value.
    let diameter = match params.get("hole_diameter") {
        Some(v) if v.as_f64() == Some(0.0) => None,
        _ => number(params, "hole_diameter", DIAMETER)?,
    }
    .or(base.diameter)
    .ok_or_else(|| {
        field(
            "hole_diameter",
            "a custom size needs a hole diameter above 0",
        )
    })?;
    let length = number(params, "insert_length", LENGTH)?.unwrap_or(base.length);
    let reserve = number(params, "depth_reserve", RESERVE)?.unwrap_or(base.reserve);
    let chamfer = number(params, "chamfer", CHAMFER)?.unwrap_or(base.chamfer);
    let through_depth = number(params, "through_depth", THROUGH_DEPTH)?.unwrap_or(0.0);
    let save_as_default = match params.get("save_as_default") {
        None | Some(Value::Null) => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field("save_as_default", "must be true or false"))?,
    };
    let depth = length + reserve;
    if through_depth > 0.0 && through_depth <= depth {
        return Err(field(
            "through_depth",
            tf(
                "must be deeper than the insert hole ({0} mm)",
                &[&decimal(depth, 2)],
            ),
        ));
    }
    let screw_d = (through_depth > 0.0).then(|| screw_clearance_diameter(size, diameter));

    let faces = params
        .get("faces")
        .and_then(Value::as_array)
        .ok_or_else(|| field("faces", "pick at least one point on a face"))?;
    if faces.is_empty() {
        return Err(field("faces", "pick at least one point on a face"));
    }
    if faces.len() > 64 {
        return Err(field("faces", "at most 64 holes at once"));
    }
    let mut calls = Vec::with_capacity(faces.len() * if screw_d.is_some() { 2 } else { 1 });
    for pick in faces {
        if pick.get("type").and_then(Value::as_str) != Some("face") {
            return Err(field("faces", "pick faces only"));
        }
        let point = pick
            .get("point")
            .and_then(Value::as_array)
            .filter(|p| p.len() == 3 && p.iter().all(|c| c.as_f64().is_some_and(f64::is_finite)))
            .ok_or_else(|| field("faces", "the selection has no valid point"))?;
        let body = pick.get("body").and_then(Value::as_str);
        let mut call = json!({ "position": point, "diameter": diameter, "depth": depth });
        if let Some(body) = body {
            call["targets"] = json!([body]);
        }
        add_chamfer(&mut call, diameter, chamfer);
        calls.push(call);
        if let Some(sd) = screw_d {
            let mut through = json!({ "position": point, "diameter": sd, "depth": through_depth });
            if let Some(body) = body {
                through["targets"] = json!([body]);
            }
            calls.push(through);
        }
    }
    let save = save_as_default.then(|| {
        let mut all = stored.as_object().cloned().unwrap_or_default();
        all.insert(
            size.to_string(),
            json!({ "hole_diameter": diameter, "insert_length": length, "depth_reserve": reserve, "chamfer": chamfer }),
        );
        Value::Object(all)
    });
    let mut reply = json!({
        "holes": faces.len(), "size": size, "diameter": diameter, "depth": depth, "chamfer": chamfer,
        "saved_as_default": save.is_some(),
    });
    if let Some(sd) = screw_d {
        reply["through_depth"] = json!(through_depth);
        reply["screw_diameter"] = json!(sd);
    }
    Ok(Plan { calls, reply, save })
}

/// The saved dimensions after resetting one size or all (`"all"`), and the reply.
pub fn reset(params: &Value, stored: &Value) -> Result<(Value, Value), PlanError> {
    let size = match params.get("size") {
        None | Some(Value::Null) => "all",
        Some(v) => v.as_str().ok_or_else(|| field("size", "must be text"))?,
    };
    let mut all = stored.as_object().cloned().unwrap_or_default();
    let removed: Vec<String> = if size == "all" {
        let keys = all.keys().cloned().collect();
        all.clear();
        keys
    } else if known_size(size) {
        all.remove(size)
            .map(|_| vec![size.to_string()])
            .unwrap_or_default()
    } else {
        return Err(field("size", tf("unknown size `{0}`", &[&size])));
    };
    Ok((Value::Object(all), json!({ "reset": removed })))
}

fn mm(n: f64) -> String {
    format!("{} mm", decimal(n, 2))
}

/// Field patches for the dialog: the chosen size's default dimensions as prefill, with their origin.
pub fn dialog_patches(values: &Value, stored: &Value) -> Value {
    let size = values
        .get("size")
        .and_then(Value::as_str)
        .filter(|s| known_size(s))
        .unwrap_or(DEFAULT_SIZE);
    let d = defaults(size, stored);
    let origin = |fallback: &str| {
        if d.stored {
            tf("Saved default for {0}", &[&size])
        } else {
            t(fallback)
        }
    };
    let mut patches = Map::new();
    match d.diameter {
        Some(dia) => {
            patches.insert(
                "hole_diameter".into(),
                json!({"default": dia, "hint": format!("{}: {}", origin("Table value"), mm(dia))}),
            );
        }
        None => {
            patches.insert(
                "hole_diameter".into(),
                json!({"hint": t("Custom size: enter the diameter")}),
            );
        }
    }
    let length_hint = if d.stored {
        format!("{}: {}", origin(""), mm(d.length))
    } else {
        tf(
            "Placeholder {0}: enter the length from the data sheet",
            &[&mm(d.length)],
        )
    };
    patches.insert(
        "insert_length".into(),
        json!({"default": d.length, "hint": length_hint}),
    );
    patches.insert(
        "depth_reserve".into(),
        json!({"default": d.reserve, "hint": format!("{}: {}", origin("Default"), mm(d.reserve))}),
    );
    patches.insert(
        "chamfer".into(),
        json!({"default": d.chamfer, "hint": format!("{}: {}", origin("Default"), mm(d.chamfer))}),
    );
    Value::Object(patches)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(x: f64) -> Value {
        json!({"type": "face", "body": "Block", "index": 4, "point": [x, 10.0, 10.0]})
    }

    fn none() -> Value {
        json!({})
    }

    #[test]
    fn m3_defaults() {
        let p = plan(&json!({"faces": [pick(10.0)]}), &none()).expect("plan");
        assert_eq!(p.calls.len(), 1);
        let c = &p.calls[0];
        assert_eq!(c["diameter"], 4.0);
        assert_eq!(c["depth"], 7.0);
        assert_eq!(c["type"], "countersink");
        assert_eq!(c["cs_diameter"], 5.0);
        assert_eq!(c["targets"], json!(["Block"]));
        assert!(p.save.is_none());
    }

    #[test]
    fn custom_diameter_overrides_table() {
        let p = plan(&json!({"size": "M4", "hole_diameter": 5.8, "chamfer": 0, "faces": [pick(1.0), pick(2.0)]}), &none()).expect("plan");
        assert_eq!(p.calls.len(), 2);
        assert_eq!(p.calls[1]["diameter"], 5.8);
        assert!(p.calls[1].get("type").is_none());
    }

    #[test]
    fn stored_values_replace_table_and_explicit_values_win() {
        let stored = json!({"M3": {"hole_diameter": 4.2, "insert_length": 5.7, "depth_reserve": 0.5, "chamfer": 0}});
        let p = plan(&json!({"faces": [pick(1.0)]}), &stored).expect("plan");
        assert_eq!(p.calls[0]["diameter"], 4.2);
        assert_eq!(p.calls[0]["depth"], 6.2);
        assert!(p.calls[0].get("type").is_none());
        let p = plan(
            &json!({"faces": [pick(1.0)], "hole_diameter": 0, "insert_length": 8}),
            &stored,
        )
        .expect("plan");
        assert_eq!(p.calls[0]["diameter"], 4.2);
        assert_eq!(p.calls[0]["depth"], 8.5);
    }

    #[test]
    fn invalid_stored_values_fall_back_to_table() {
        let stored =
            json!({"M3": {"hole_diameter": "x", "insert_length": -3, "chamfer": 1e9}, "M4": 7});
        assert_eq!(
            defaults("M3", &stored),
            Dims {
                diameter: Some(4.0),
                length: 6.0,
                reserve: 1.0,
                chamfer: 0.5,
                stored: false
            }
        );
        assert_eq!(defaults("M4", &stored).diameter, Some(5.6));
        assert_eq!(defaults("M3", &json!("kaputt")).diameter, Some(4.0));
    }

    #[test]
    fn save_keeps_other_sizes() {
        let stored = json!({"M4": {"hole_diameter": 5.7}});
        let p = plan(
            &json!({"faces": [pick(1.0)], "insert_length": 5.7, "save_as_default": true}),
            &stored,
        )
        .expect("plan");
        let saved = p.save.expect("save");
        assert_eq!(saved["M4"]["hole_diameter"], 5.7);
        assert_eq!(
            saved["M3"],
            json!({"hole_diameter": 4.0, "insert_length": 5.7, "depth_reserve": 1.0, "chamfer": 0.5})
        );
        assert_eq!(p.reply["saved_as_default"], true);
    }

    #[test]
    fn custom_size_uses_stored_diameter() {
        let stored = json!({"custom": {"hole_diameter": 9.6}});
        let p = plan(&json!({"size": "custom", "faces": [pick(1.0)]}), &stored).expect("plan");
        assert_eq!(p.calls[0]["diameter"], 9.6);
        assert!(plan(&json!({"size": "custom", "faces": [pick(1.0)]}), &none()).is_err());
    }

    #[test]
    fn reset_one_or_all() {
        let stored = json!({"M3": {"hole_diameter": 4.2}, "M4": {"hole_diameter": 5.7}});
        let (left, reply) = reset(&json!({"size": "M3"}), &stored).expect("reset");
        assert_eq!(left, json!({"M4": {"hole_diameter": 5.7}}));
        assert_eq!(reply, json!({"reset": ["M3"]}));
        let (left, reply) = reset(&json!({}), &stored).expect("reset");
        assert_eq!(left, json!({}));
        assert_eq!(reply["reset"].as_array().map(Vec::len), Some(2));
        assert!(reset(&json!({"size": "M99"}), &stored).is_err());
    }

    #[test]
    fn dialog_prefills_and_names_the_origin() {
        let p = dialog_patches(&json!({"size": "M4"}), &none());
        assert_eq!(p["hole_diameter"]["default"], 5.6);
        assert_eq!(p["hole_diameter"]["hint"], "Table value: 5.6 mm");
        assert!(
            p["insert_length"]["hint"]
                .as_str()
                .is_some_and(|h| h.starts_with("Placeholder"))
        );
        let stored = json!({"M4": {"hole_diameter": 5.75, "insert_length": 8.1}});
        let p = dialog_patches(&json!({"size": "M4"}), &stored);
        assert_eq!(p["hole_diameter"]["default"], 5.75);
        assert_eq!(p["insert_length"]["hint"], "Saved default for M4: 8.1 mm");
        let p = dialog_patches(&json!({"size": "custom"}), &none());
        assert!(p["hole_diameter"].get("default").is_none());
        let p = dialog_patches(&json!(null), &none());
        assert_eq!(p["hole_diameter"]["default"], 4.0);
    }

    #[test]
    fn hostile_params_never_panic() {
        for v in [
            json!(null),
            json!([]),
            json!({"faces": "x"}),
            json!({"faces": []}),
            json!({"faces": [{"type": "edge", "point": [0, 0, 0]}]}),
            json!({"faces": [{"type": "face", "point": [0, 0]}]}),
            json!({"faces": [pick(0.0)], "size": "M99"}),
            json!({"faces": [pick(0.0)], "size": "custom"}),
            json!({"faces": [pick(0.0)], "insert_length": -1}),
            json!({"faces": [pick(0.0)], "chamfer": "a"}),
            json!({"faces": [pick(0.0)], "hole_diameter": 1e300}),
            json!({"faces": [pick(0.0)], "save_as_default": "ja"}),
        ] {
            assert!(plan(&v, &none()).is_err(), "{v}");
        }
        for v in [json!(null), json!({"size": 3}), json!({"size": "M99"})] {
            let _ = dialog_patches(&v, &json!([1, 2]));
            let _ = reset(&v, &json!(null));
        }
    }

    #[test]
    fn m25_m8_and_through_depth() {
        let p25 = plan(&json!({"size": "M2.5", "faces": [pick(5.0)], "through_depth": 15.0}), &none())
            .expect("m2.5 plan");
        assert_eq!(p25.calls.len(), 2);
        assert_eq!(p25.calls[0]["diameter"], 3.5);
        assert_eq!(p25.calls[1]["diameter"], 2.7);
        assert_eq!(p25.calls[1]["depth"], 15.0);
        assert_eq!(p25.reply["holes"], 1);
        assert_eq!(p25.reply["screw_diameter"], 2.7);

        let p8 = plan(&json!({"size": "M8", "faces": [pick(5.0)]}), &none()).expect("m8 plan");
        assert_eq!(p8.calls.len(), 1);
        assert_eq!(p8.calls[0]["diameter"], 10.0);

        let err = plan(&json!({"faces": [pick(5.0)], "through_depth": 5.0}), &none())
            .expect_err("through_depth <= depth must fail");
        assert_eq!(
            err,
            PlanError::Field {
                field: "through_depth",
                reason: "must be deeper than the insert hole (7 mm)".into(),
            }
        );
    }
}
