//! Test plate for heat-set inserts: a plate with one blind hole per diameter for a single insert
//! size, and saving the hole that held best. Pure and testable without the host.
//!
//! Hole `i` is marked with `i + 1` dots, like the tolerance plate. Every hole has the depth and
//! chamfer `heat-set-hole` would use, so the insert is tried under the same conditions. The last
//! plate is remembered per user (user storage key `insert-test`), so that saving only asks for
//! the number of dots:
//! `{"size": "M3", "insert_length": 5.7, "depth_reserve": 1, "chamfer": 0.5, "diameters": [3.8, …]}`.

use serde_json::{Value, json};

use crate::heat_set::{self, CUSTOM, DEFAULT_SIZE, PlanError, field};
use crate::i18n::{decimal, t, tf};
use crate::tolerance;

pub const PLATE: &str = "Insert test plate";

const DIAMETER: (f64, f64) = (1.0, 50.0);
const LENGTH: (f64, f64) = (1.0, 60.0);
const MAX_HOLES: usize = 8;
/// Solid floor under the holes, in mm.
const FLOOR: f64 = 1.0;

/// The plate as host calls; the cuts and holes come without `targets`, like `tolerance::Coupon`.
#[derive(Debug, Clone, PartialEq)]
pub struct Plate {
    pub plate: Value,
    pub dots: Vec<Value>,
    pub holes: Vec<Value>,
    /// What to remember for `save`.
    pub last: Value,
}

/// Whether a `tolerance-test` or `tolerance-save` call is about inserts: `key` is its choice.
pub fn wanted(params: &Value, key: &'static str) -> Result<bool, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::String(s)) if s == "clearance" => Ok(false),
        Some(Value::String(s)) if s == "insert" => Ok(true),
        Some(_) => Err(field(key, "must be `clearance` or `insert`")),
    }
}

fn size_param(params: &Value) -> Result<&str, PlanError> {
    let size = match params.get("size") {
        None | Some(Value::Null) => DEFAULT_SIZE,
        Some(v) => v.as_str().ok_or_else(|| field("size", "must be text"))?,
    };
    if heat_set::known_size(size) {
        Ok(size)
    } else {
        Err(field("size", tf("unknown size `{0}`", &[&size])))
    }
}

/// A number parameter where 0 or nothing means `None`.
fn or_auto(
    params: &Value,
    key: &'static str,
    range: (f64, f64),
) -> Result<Option<f64>, PlanError> {
    match params.get(key) {
        Some(v) if v.as_f64() == Some(0.0) => Ok(None),
        None | Some(Value::Null) => Ok(None),
        Some(_) => tolerance::number(params, key, 0.0, range).map(Some),
    }
}

/// The holes' diameters: around the size's own value, or from the first one given.
fn diameters(params: &Value, sizes: &Value) -> Result<Vec<f64>, PlanError> {
    let (step, count) = tolerance::steps(params)?;
    let first = match or_auto(params, "first_diameter", DIAMETER)? {
        Some(first) => first,
        None => {
            let middle = heat_set::defaults(size_param(params)?, sizes)
                .diameter
                .ok_or_else(|| {
                    field(
                        "first_diameter",
                        "a custom size needs a hole diameter above 0",
                    )
                })?;
            (middle - step * ((count - 1) / 2) as f64).max(DIAMETER.0)
        }
    };
    let all: Vec<f64> = (0..count)
        .map(|i| tolerance::round(first + step * i as f64))
        .collect();
    if all.iter().any(|d| *d > DIAMETER.1) {
        return Err(field(
            "first_diameter",
            tf("must be between {0} and {1}", &[&DIAMETER.0, &DIAMETER.1]),
        ));
    }
    Ok(all)
}

/// The plate for `tolerance-test`, starting at X = `at`; `sizes` are the active profile's saved
/// insert dimensions.
pub fn plate(params: &Value, sizes: &Value, at: f64) -> Result<Plate, PlanError> {
    let size = size_param(params)?;
    let base = heat_set::defaults(size, sizes);
    let length = or_auto(params, "insert_length", LENGTH)?.unwrap_or(base.length);
    let diameters = diameters(params, sizes)?;
    let depth = tolerance::round(length + base.reserve);
    let height = tolerance::round(depth + FLOOR);
    let widest = diameters.iter().copied().fold(0.0, f64::max) + 2.0 * base.chamfer;
    let layout = tolerance::Layout::new(widest, diameters.len(), at);
    let mut dots = Vec::new();
    let mut holes = Vec::with_capacity(diameters.len());
    for (i, d) in diameters.iter().enumerate() {
        let [x, y] = layout.hole(i);
        let mut call = json!({ "position": [x, y, height], "diameter": d, "depth": depth });
        heat_set::add_chamfer(&mut call, *d, base.chamfer);
        holes.push(call);
        dots.extend(layout.dots(i, height));
    }
    Ok(Plate {
        plate: layout.plate(height, PLATE),
        dots,
        holes,
        last: json!({
            "size": size,
            "insert_length": length,
            "depth_reserve": base.reserve,
            "chamfer": base.chamfer,
            "diameters": diameters,
        }),
    })
}

fn list(last: &Value) -> Vec<f64> {
    last.get("diameters")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .filter(|d| (DIAMETER.0..=DIAMETER.1).contains(d))
        .take(MAX_HOLES)
        .collect()
}

/// The size of a remembered plate that can still be used.
fn last_size(last: &Value) -> Option<&str> {
    let size = last.get("size")?.as_str()?;
    (heat_set::known_size(size) && !list(last).is_empty()).then_some(size)
}

/// The reply, with the plate's real name.
pub fn reply(p: &Plate, plate: &str) -> Value {
    let holes: Vec<Value> = list(&p.last)
        .iter()
        .enumerate()
        .map(|(i, d)| json!({ "marks": i + 1, "hole_diameter": d }))
        .collect();
    json!({
        "plate": plate,
        "size": p.last["size"],
        "holes": holes,
        "depth": p.holes[0]["depth"],
        "next": t("Print the plate, press an insert into each hole (hole 1 has one dot) and save the hole it sits in best with Save test result."),
    })
}

/// `tolerance-save` for an insert: the size and its new dimensions, from a hole of the last
/// plate or, without one, from a typed diameter. `sizes` are the profile's saved dimensions.
pub fn save_request(
    params: &Value,
    last: &Value,
    sizes: &Value,
) -> Result<(String, Value), PlanError> {
    let hole = match params.get("hole") {
        None | Some(Value::Null) => "",
        Some(v) => v
            .as_str()
            .ok_or_else(|| field("hole", "must be text"))?
            .trim(),
    };
    if !hole.is_empty() {
        let size = last_size(last)
            .ok_or_else(|| field("hole", "no insert test made yet: enter the diameter"))?;
        let holes = list(last);
        let d = hole
            .parse::<usize>()
            .ok()
            .and_then(|n| holes.get(n.checked_sub(1)?))
            .ok_or_else(|| {
                field(
                    "hole",
                    tf("the last plate has holes 1 to {0}", &[&holes.len()]),
                )
            })?;
        let mut dims = json!({ "hole_diameter": d });
        for key in ["insert_length", "depth_reserve", "chamfer"] {
            if let Some(n) = last.get(key).filter(|n| n.is_number()) {
                dims[key] = n.clone();
            }
        }
        return Ok((size.to_string(), dims));
    }
    let size = size_param(params)?;
    let d = or_auto(params, "hole_diameter", DIAMETER)?
        .ok_or_else(|| field("hole", "choose the hole that fitted, or enter its diameter"))?;
    let base = heat_set::defaults(size, sizes);
    Ok((
        size.to_string(),
        json!({
            "hole_diameter": d,
            "insert_length": base.length,
            "depth_reserve": base.reserve,
            "chamfer": base.chamfer,
        }),
    ))
}

/// Dialog patches for `tolerance-test`: the size's insert length and the diameters to be made.
pub fn test_patches(values: &Value, sizes: &Value) -> Value {
    if wanted(values, "test") != Ok(true) {
        return json!({});
    }
    let size = size_param(values).unwrap_or(DEFAULT_SIZE);
    let hint = match diameters(values, sizes) {
        Ok(all) => {
            let text: Vec<String> = all.iter().map(|d| decimal(*d, 3)).collect();
            tf("Holes: {0} mm.", &[&text.join(" / ")])
        }
        Err(_) if size == CUSTOM => t("Custom size: enter the diameter"),
        Err(_) => String::new(),
    };
    json!({
        "insert_length": { "default": heat_set::defaults(size, sizes).length },
        "first_diameter": { "hint": hint },
    })
}

/// Dialog patches for `tolerance-save`: the last plate's holes to choose from. None is chosen
/// beforehand, so that nobody saves a hole they did not try.
pub fn save_patches(values: &Value, last: &Value) -> Value {
    if wanted(values, "save") != Ok(true) {
        return json!({});
    }
    let Some(size) = last_size(last) else {
        return json!({ "hole": {
            "choices": [],
            "hint": t("No insert test made yet: enter size and diameter below, or make one with Tolerance test."),
        } });
    };
    let mut choices = vec![json!({ "const": "", "title": t("Enter the diameter") })];
    for (i, d) in list(last).iter().enumerate() {
        let n = i + 1;
        let title = tf(
            "{0}, hole {1} (dots: {1}): {2} mm",
            &[&size, &n, &decimal(*d, 3)],
        );
        choices.push(json!({ "const": n.to_string(), "title": title }));
    }
    json!({ "hole": {
        "choices": choices,
        "hint": t("The holes of your last insert test plate."),
    } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_plate_is_around_the_table_value() {
        let p = plate(&json!({}), &json!({}), 0.0).expect("plate");
        assert_eq!(p.last["diameters"], json!([3.8, 3.9, 4.0, 4.1, 4.2]));
        assert_eq!(p.holes.len(), 5);
        assert_eq!(p.dots.len(), 15);
        // Depth 6 + 1, floor 1.
        assert_eq!(p.plate["height"], 8.0);
        assert_eq!(p.holes[2]["depth"], 7.0);
        assert_eq!(p.holes[2]["cs_diameter"], 5.0);
        // pitch = max(4.2 + 1 + 6, 2.4 * 5 + 2) = 14
        assert_eq!(p.plate["length"], 70.0);
        assert_eq!(p.holes[0]["position"], json!([7.0, 7.0, 8.0]));
        let r = reply(&p, "Insert test plate (2)");
        assert_eq!(r["plate"], "Insert test plate (2)");
        assert_eq!(r["holes"][4], json!({"marks": 5, "hole_diameter": 4.2}));
    }

    #[test]
    fn plate_follows_saved_and_typed_values() {
        let sizes = json!({"M4": {"hole_diameter": 5.7, "insert_length": 8.0, "chamfer": 0}});
        let p = plate(
            &json!({"size": "M4", "count": 3, "step": 0.2}),
            &sizes,
            10.0,
        )
        .expect("plate");
        assert_eq!(p.last["diameters"], json!([5.5, 5.7, 5.9]));
        assert!(p.holes[0].get("type").is_none());
        assert_eq!(p.holes[0]["depth"], 9.0);
        let p = plate(
            &json!({"size": "custom", "first_diameter": 9, "insert_length": 12, "count": 2}),
            &json!({}),
            0.0,
        )
        .expect("plate");
        assert_eq!(p.last["diameters"], json!([9.0, 9.1]));
        assert_eq!(p.holes[0]["depth"], 13.0);
    }

    #[test]
    fn a_hole_of_the_plate_is_saved() {
        let p = plate(&json!({"insert_length": 5.7}), &json!({}), 0.0).expect("plate");
        let (size, dims) =
            save_request(&json!({"hole": "4"}), &p.last, &json!({})).expect("save");
        assert_eq!(size, "M3");
        assert_eq!(
            dims,
            json!({"hole_diameter": 4.1, "insert_length": 5.7, "depth_reserve": 1.0, "chamfer": 0.5})
        );
        let (size, dims) = save_request(
            &json!({"size": "M5", "hole_diameter": 6.6}),
            &p.last,
            &json!({"M5": {"insert_length": 9.5}}),
        )
        .expect("save");
        assert_eq!((size.as_str(), &dims["insert_length"]), ("M5", &json!(9.5)));
        assert_eq!(dims["hole_diameter"], 6.6);
    }

    #[test]
    fn bad_input_is_refused() {
        let last = plate(&json!({}), &json!({}), 0.0).expect("plate").last;
        for p in [
            json!({}),
            json!({"hole": "0"}),
            json!({"hole": "6"}),
            json!({"hole": "x"}),
            json!({"hole": 3}),
            json!({"hole_diameter": 0.5}),
            json!({"hole_diameter": 4, "size": "M99"}),
        ] {
            assert!(save_request(&p, &last, &json!({})).is_err(), "{p}");
        }
        assert!(save_request(&json!({"hole": "1"}), &json!(null), &json!({})).is_err());
        assert!(save_request(&json!({"hole": "1"}), &json!({"size": "M3"}), &json!({})).is_err());
        for p in [
            json!({"size": "custom"}),
            json!({"size": 3}),
            json!({"first_diameter": 0.5}),
            json!({"first_diameter": 49.9, "step": 0.5}),
            json!({"count": 9}),
            json!({"insert_length": 100}),
        ] {
            assert!(plate(&p, &json!({}), 0.0).is_err(), "{p}");
        }
        assert!(wanted(&json!({"test": "x"}), "test").is_err());
    }

    #[test]
    fn dialogs_list_the_last_plate() {
        let last = plate(&json!({}), &json!({}), 0.0).expect("plate").last;
        let p = save_patches(&json!({"save": "insert"}), &last);
        assert_eq!(p["hole"]["choices"][0]["const"], "");
        assert_eq!(
            p["hole"]["choices"][3],
            json!({"const": "3", "title": "M3, hole 3 (dots: 3): 4 mm"})
        );
        assert!(p["hole"].get("default").is_none());
        let p = save_patches(&json!({"save": "insert"}), &json!(null));
        assert_eq!(p["hole"]["choices"], json!([]));
        assert_eq!(save_patches(&json!({}), &last), json!({}));
        let p = test_patches(&json!({"test": "insert", "size": "M4"}), &json!({}));
        assert_eq!(p["insert_length"]["default"], 6.0);
        assert_eq!(
            p["first_diameter"]["hint"],
            "Holes: 5.4 / 5.5 / 5.6 / 5.7 / 5.8 mm."
        );
    }
}
