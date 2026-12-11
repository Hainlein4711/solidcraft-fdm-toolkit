//! Print notes: what the Preflight check found, written out as plain sentences per body, ready to
//! paste into a model's description or a print log. Pure and testable without the host.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, t, tf};
use crate::preflight::{Fit, Profile, Row};

/// The bodies to describe; empty: every body.
pub fn request(params: &Value) -> Result<Vec<String>, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let picks = match params.get("bodies") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a,
        Some(_) => return Err(field("bodies", "pick bodies only")),
    };
    let mut bodies: Vec<String> = Vec::new();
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
    Ok(bodies)
}

/// The rows of the bodies asked for, in the design's order; every row when `bodies` is empty.
/// An error names a body the design does not have.
pub fn pick<'a>(rows: &'a [Row], bodies: &[String]) -> Result<Vec<&'a Row>, PlanError> {
    if let Some(missing) = bodies.iter().find(|b| !rows.iter().any(|r| &r.body == *b)) {
        return Err(field(
            "bodies",
            tf("no body named `{0}` in the design", &[missing]),
        ));
    }
    let out: Vec<&Row> = rows
        .iter()
        .filter(|r| bodies.is_empty() || bodies.contains(&r.body))
        .collect();
    if out.is_empty() {
        return Err(field("bodies", "the design has no bodies"));
    }
    Ok(out)
}

fn mm(n: f64) -> String {
    decimal(n, 1)
}

/// The sentences for one body.
pub fn body_lines(r: &Row, p: &Profile) -> Vec<String> {
    let mut out = Vec::new();
    match r.orientation.strip_prefix("print face ") {
        Some(face) => out.push(tf(
            "Print on face {0} (set as print face; Send to Slicer and STL or 3MF export lay it down).",
            &[&face],
        )),
        None => out.push(t("Print as modelled, bottom down.")),
    }
    if r.status == "Not closed" {
        out.push(t("Not a closed body: repair it before slicing."));
    } else {
        match r.overhang_mm2 {
            None => out.push(t("Overhang not measured.")),
            Some(a) if a >= crate::preflight::OVERHANG_NONE_MM2 => out.push(tf(
                "Needs supports: about {0} mm² overhang steeper than 45°.",
                &[&decimal(a, 0)],
            )),
            Some(_) => out.push(t("No supports needed.")),
        }
    }
    let bed = format!(
        "{} × {} × {}",
        decimal(p.bed_x, 0),
        decimal(p.bed_y, 0),
        decimal(p.bed_z, 0)
    );
    match r.fit {
        Fit::Fits | Fit::HeightFits => {}
        Fit::TurnOnBed => out.push(t("Turn it 90° on the bed to fit.")),
        Fit::TooBig | Fit::TooTall => out.push(tf(
            "Too big for your printer ({0} mm): split it with Split for printer.",
            &[&bed],
        )),
    }
    out.push(tf("Size: {0} mm.", &[&r.size]));
    out.push(tf(
        "Filament: about {0} g ({1} m), cost about {2}.",
        &[
            &mm(r.filament_g),
            &decimal(r.filament_m, 2),
            &decimal(r.cost, 2),
        ],
    ));
    out
}

/// The whole text: a heading line, then one paragraph per body.
pub fn text(rows: &[&Row], p: &Profile) -> String {
    let mut out = vec![tf(
        "Print notes for {0} at {1}% material (FDM Toolkit):",
        &[
            &format!(
                "{} × {} × {} mm",
                decimal(p.bed_x, 0),
                decimal(p.bed_y, 0),
                decimal(p.bed_z, 0)
            ),
            &decimal(p.fill_percent, 0),
        ],
    )];
    for r in rows {
        out.push(String::new());
        out.push(format!("{}: {}", r.body, body_lines(r, p).join(" ")));
    }
    if rows.len() > 1 {
        let g: f64 = rows.iter().map(|r| r.filament_g).sum();
        let cost: f64 = rows.iter().map(|r| r.cost).sum();
        out.push(String::new());
        out.push(tf(
            "Together: about {0} g filament, cost about {1}.",
            &[&mm(g), &decimal(cost, 2)],
        ));
    }
    out.join("\n")
}

pub fn reply(rows: &[&Row], p: &Profile) -> Value {
    json!({
        "text": text(rows, p),
        "bodies": rows.iter().map(|r| json!({
            "body": r.body,
            "status": r.status,
            "orientation": r.orientation,
            "fit": r.fit.label(),
            "notes": body_lines(r, p),
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preflight::{Body, DEFAULT_PROFILE, Overhang, row};

    fn rows() -> Vec<Row> {
        let p = DEFAULT_PROFILE;
        let a = Body {
            name: "Bracket".into(),
            closed: true,
            volume_mm3: 10_000.0,
            size: [40.0, 20.0, 10.0],
        };
        let b = Body {
            name: "Beam".into(),
            closed: true,
            volume_mm3: 2_000.0,
            size: [300.0, 10.0, 10.0],
        };
        vec![
            row(
                &a,
                None,
                [0.0, 0.0, 1.0],
                Some(Overhang {
                    area_mm2: 0.0,
                    height_mm: None,
                }),
                &p,
            ),
            row(
                &b,
                Some("Face3"),
                [0.0, 0.0, 1.0],
                Some(Overhang {
                    area_mm2: 120.4,
                    height_mm: None,
                }),
                &p,
            ),
        ]
    }

    #[test]
    fn requests() {
        assert_eq!(request(&json!({})), Ok(vec![]));
        assert_eq!(
            request(&json!({"bodies": ["A", {"type": "body", "name": "B"}, "A"]})),
            Ok(vec!["A".to_string(), "B".to_string()])
        );
        assert!(request(&json!({"bodies": [{"type": "sketch"}]})).is_err());
        assert!(request(&json!({"bodies": "A"})).is_err());
        assert!(request(&json!([])).is_err());
    }

    #[test]
    fn picks_rows() {
        let r = rows();
        assert_eq!(pick(&r, &[]).map(|v| v.len()), Ok(2));
        assert_eq!(
            pick(&r, &["Beam".into()]).map(|v| v[0].body.clone()),
            Ok("Beam".into())
        );
        assert!(pick(&r, &["Nope".into()]).is_err());
        assert!(pick(&[], &[]).is_err());
    }

    #[test]
    fn writes_text() {
        crate::i18n::set(crate::i18n::Lang::En);
        let p = DEFAULT_PROFILE;
        let r = rows();
        let picked: Vec<&Row> = r.iter().collect();
        let text = text(&picked, &p);
        assert!(text.starts_with("Print notes for 220 × 220 × 250 mm at 100% material"));
        assert!(text.contains(
            "Bracket: Print as modelled, bottom down. No supports needed. Size: 40.0 × 20.0 × 10.0 mm. Filament: about 12.4 g (4.16 m), cost about 0.25."
        ));
        assert!(text.contains("Beam: Print on face Face3"));
        assert!(text.contains("Needs supports: about 120 mm²"));
        assert!(text.contains("Too big for your printer (220 × 220 × 250 mm)"));
        assert!(text.contains("Together: about 14.9 g filament"));
        let rep = reply(&picked, &p);
        assert_eq!(rep["bodies"][1]["status"], "Too big");
        assert_eq!(rep["bodies"][1]["notes"].as_array().map(Vec::len), Some(5));
    }
}
