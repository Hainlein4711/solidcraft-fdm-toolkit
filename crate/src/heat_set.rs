//! Aufnahmebohrung für Gewindeeinsätze: reine Planung ohne Host-Aufrufe, damit sie nativ testbar ist.

use serde_json::{Value, json};

/// Bohrungsdurchmesser je Gewindegröße in mm (Startwerte).
///
/// Quelle M3 bis M6: Accu, „Threaded insert hole size charts for 3D printing“, Heat-Set-Tabelle
/// (Pilotbohrung, Toleranz -0/+0,1 mm). M2: dieselbe Seite nennt 3,0 bis 3,2 mm; gewählt 3,2 mm.
/// Andere Hersteller weichen ab: vor dem Druck mit dem Datenblatt des eigenen Einsatzes abgleichen.
pub const SIZES: &[(&str, f64)] = &[("M2", 3.2), ("M3", 4.0), ("M3.5", 4.8), ("M4", 5.6), ("M5", 6.4), ("M6", 8.0)];

pub const DEFAULT_SIZE: &str = "M3";
pub const DEFAULT_INSERT_LENGTH: f64 = 6.0;
pub const DEFAULT_DEPTH_RESERVE: f64 = 1.0;
pub const DEFAULT_CHAMFER: f64 = 0.5;

#[derive(Debug, PartialEq)]
pub enum PlanError {
    Field { field: &'static str, reason: String },
}

#[derive(Debug)]
pub struct Plan {
    /// Parameter je `solid.hole`-Aufruf, einer pro gewähltem Punkt.
    pub calls: Vec<Value>,
    /// Antwort des Eintrags.
    pub reply: Value,
}

fn field(field: &'static str, reason: impl Into<String>) -> PlanError {
    PlanError::Field { field, reason: reason.into() }
}

fn number(params: &Value, key: &'static str, default: f64, min: f64, max: f64) -> Result<f64, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "muss eine Zahl sein"))?;
            if !n.is_finite() || n < min || n > max {
                return Err(field(key, format!("muss zwischen {min} und {max} liegen")));
            }
            Ok(n)
        }
    }
}

/// Plant die Bohrungen aus den Eintragsparametern.
pub fn plan(params: &Value) -> Result<Plan, PlanError> {
    if !params.is_object() {
        return Err(field("params", "muss ein Objekt sein"));
    }
    let size = match params.get("size") {
        None | Some(Value::Null) => DEFAULT_SIZE,
        Some(v) => v.as_str().ok_or_else(|| field("size", "muss ein Text sein"))?,
    };
    let table = SIZES.iter().find(|(s, _)| *s == size).map(|(_, d)| *d);
    let custom = number(params, "hole_diameter", 0.0, 0.0, 50.0)?;
    let diameter = if custom > 0.0 {
        custom
    } else if size == "custom" {
        return Err(field("hole_diameter", "bei eigener Größe einen Bohrungsdurchmesser über 0 angeben"));
    } else {
        table.ok_or_else(|| field("size", format!("unbekannte Größe `{size}`")))?
    };
    if diameter < 1.0 {
        return Err(field("hole_diameter", "muss mindestens 1 mm sein"));
    }
    let length = number(params, "insert_length", DEFAULT_INSERT_LENGTH, 1.0, 60.0)?;
    let reserve = number(params, "depth_reserve", DEFAULT_DEPTH_RESERVE, 0.0, 20.0)?;
    let chamfer = number(params, "chamfer", DEFAULT_CHAMFER, 0.0, 5.0)?;
    let depth = length + reserve;

    let faces = params.get("faces").and_then(Value::as_array).ok_or_else(|| field("faces", "mindestens einen Punkt auf einer Fläche wählen"))?;
    if faces.is_empty() {
        return Err(field("faces", "mindestens einen Punkt auf einer Fläche wählen"));
    }
    if faces.len() > 64 {
        return Err(field("faces", "höchstens 64 Bohrungen auf einmal"));
    }
    let mut calls = Vec::with_capacity(faces.len());
    for pick in faces {
        if pick.get("type").and_then(Value::as_str) != Some("face") {
            return Err(field("faces", "nur Flächen wählen"));
        }
        let point = pick
            .get("point")
            .and_then(Value::as_array)
            .filter(|p| p.len() == 3 && p.iter().all(|c| c.as_f64().is_some_and(f64::is_finite)))
            .ok_or_else(|| field("faces", "die Auswahl enthält keinen gültigen Punkt"))?;
        let mut call = json!({ "position": point, "diameter": diameter, "depth": depth });
        if let Some(body) = pick.get("body").and_then(Value::as_str) {
            call["targets"] = json!([body]);
        }
        if chamfer > 0.0 {
            call["type"] = json!("countersink");
            call["cs_diameter"] = json!(diameter + 2.0 * chamfer);
            call["cs_angle"] = json!(90.0);
        }
        calls.push(call);
    }
    let reply = json!({ "holes": calls.len(), "diameter": diameter, "depth": depth, "chamfer": chamfer });
    Ok(Plan { calls, reply })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(x: f64) -> Value {
        json!({"type": "face", "body": "Block", "index": 4, "point": [x, 10.0, 10.0]})
    }

    #[test]
    fn m3_defaults() {
        let p = plan(&json!({"faces": [pick(10.0)]})).expect("plan");
        assert_eq!(p.calls.len(), 1);
        let c = &p.calls[0];
        assert_eq!(c["diameter"], 4.0);
        assert_eq!(c["depth"], 7.0);
        assert_eq!(c["type"], "countersink");
        assert_eq!(c["cs_diameter"], 5.0);
        assert_eq!(c["targets"], json!(["Block"]));
    }

    #[test]
    fn custom_diameter_overrides_table() {
        let p = plan(&json!({"size": "M4", "hole_diameter": 5.8, "chamfer": 0, "faces": [pick(1.0), pick(2.0)]})).expect("plan");
        assert_eq!(p.calls.len(), 2);
        assert_eq!(p.calls[1]["diameter"], 5.8);
        assert!(p.calls[1].get("type").is_none());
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
        ] {
            assert!(plan(&v).is_err(), "{v}");
        }
    }
}
