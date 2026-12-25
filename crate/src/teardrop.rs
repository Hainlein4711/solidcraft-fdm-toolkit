//! Support-free horizontal teardrop holes for FDM 3D printing.
//! Pure planning without host calls, so it can be tested natively.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field, screw_clearance_diameter};
use crate::i18n::{decimal, tf};
use crate::label::rounded;
use crate::nut::{Pick, parse_picks};

const DEFAULT_SIZE: &str = "M4";
const CUSTOM: &str = "custom";
pub const DEFAULT_CLEARANCE: f64 = 0.2;

const DIA_RANGE: (f64, f64) = (0.0, 60.0);
const DEPTH_RANGE: (f64, f64) = (1.0, 200.0);
const CHAMFER_RANGE: (f64, f64) = (0.0, 4.0);
const ANGLE_RANGE: (f64, f64) = (0.0, 360.0);
const CLEARANCE_RANGE: (f64, f64) = (0.0, 2.0);

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub picks: Vec<Pick>,
    pub size: String,
    pub diameter: f64,
    pub depth: f64,
    pub chamfer: f64,
    pub angle: f64,
    pub clearance: f64,
    pub clearance_source: &'static str,
}

impl Request {
    pub fn effective_diameter(&self) -> f64 {
        round(self.diameter + 2.0 * self.clearance)
    }
}

fn round(x: f64) -> f64 {
    let r = (x * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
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

pub fn request(params: &Value, saved_clearance: Option<f64>) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let picks = parse_picks(params, "at most 64 holes at once")?;
    let size = match params.get("size") {
        None | Some(Value::Null) => DEFAULT_SIZE,
        Some(v) => v.as_str().ok_or_else(|| field("size", "must be text"))?,
    };
    let custom_d = number(params, "diameter", 0.0, DIA_RANGE)?;
    let diameter = if size == CUSTOM {
        if custom_d <= 0.0 {
            return Err(field("diameter", "a custom hole needs a diameter above 0"));
        }
        custom_d
    } else if matches!(size, "M2" | "M2.5" | "M3" | "M3.5" | "M4" | "M5" | "M6" | "M8") {
        if custom_d > 0.0 {
            custom_d
        } else {
            screw_clearance_diameter(size, 4.3)
        }
    } else {
        return Err(field("size", "unknown screw size"));
    };

    let depth = number(params, "depth", 12.0, DEPTH_RANGE)?;
    let chamfer = number(params, "chamfer", 0.4, CHAMFER_RANGE)?;
    let angle = number(params, "angle", 0.0, ANGLE_RANGE)?;
    let cl_in = number(params, "clearance", -1.0, (-1.0, CLEARANCE_RANGE.1))?;
    let (clearance, clearance_source) = if cl_in >= 0.0 {
        (cl_in, "parameter")
    } else if let Some(s) = saved_clearance.filter(|c| *c >= 0.0 && *c <= CLEARANCE_RANGE.1) {
        (s, "saved")
    } else {
        (DEFAULT_CLEARANCE, "default")
    };

    Ok(Request {
        picks,
        size: size.to_string(),
        diameter,
        depth,
        chamfer,
        angle,
        clearance,
        clearance_source,
    })
}

pub fn rotate_frame(x: [f64; 3], y: [f64; 3], angle_deg: f64) -> ([f64; 3], [f64; 3]) {
    let rad = angle_deg.to_radians();
    let (s, c) = (rad.sin(), rad.cos());
    let u = [
        round(x[0] * c + y[0] * s),
        round(x[1] * c + y[1] * s),
        round(x[2] * c + y[2] * s),
    ];
    let v = [
        round(-x[0] * s + y[0] * c),
        round(-x[1] * s + y[1] * c),
        round(-x[2] * s + y[2] * c),
    ];
    (u, v)
}

pub fn cylinder_call(r: &Request, pick: &Pick, n: [f64; 3]) -> Value {
    let base = [
        pick.point[0] + n[0] * 0.2,
        pick.point[1] + n[1] * 0.2,
        pick.point[2] + n[2] * 0.2,
    ];
    json!({
        "base": rounded(base),
        "axis": rounded([-n[0], -n[1], -n[2]]),
        "diameter": r.effective_diameter(),
        "height": round(r.depth + 0.2),
        "operation": "cut",
        "targets": [&pick.body],
    })
}

pub fn chamfer_call(r: &Request, pick: &Pick, n: [f64; 3]) -> Option<Value> {
    if r.chamfer <= 0.05 {
        return None;
    }
    let d = r.effective_diameter();
    let base = [
        pick.point[0] + n[0] * 0.1,
        pick.point[1] + n[1] * 0.1,
        pick.point[2] + n[2] * 0.1,
    ];
    Some(json!({
        "base": rounded(base),
        "axis": rounded([-n[0], -n[1], -n[2]]),
        "diameter": round(d + 2.0 * r.chamfer),
        "top_diameter": d,
        "height": round(r.chamfer + 0.1),
        "operation": "cut",
        "targets": [&pick.body],
    }))
}

pub fn roof_sketch_call(pick: &Pick, x_dir: [f64; 3], y_dir: [f64; 3]) -> Value {
    json!({
        "plane": {
            "origin": rounded(pick.point),
            "x_dir": rounded(x_dir),
            "y_dir": rounded(y_dir),
        },
        "name": "Teardrop roof",
    })
}

pub fn roof_line_call(r: &Request, sketch: &Value) -> Value {
    let radius = r.effective_diameter() / 2.0;
    let s45 = std::f64::consts::FRAC_1_SQRT_2;
    let tx = round(radius * s45);
    let ty = round(radius * s45);
    let peak = round(radius * std::f64::consts::SQRT_2);
    json!({
        "points": [[-tx, ty], [0.0, peak], [tx, ty], [0.0, 0.0]],
        "closed": true,
        "sketch": sketch,
    })
}

pub fn roof_extrude_call(r: &Request, body: &str, sketch: &Value) -> Value {
    json!({
        "sketch": sketch,
        "distance": round(r.depth),
        "direction": "negative",
        "operation": "cut",
        "targets": [body],
    })
}

pub fn reply(r: &Request) -> Value {
    json!({
        "count": r.picks.len(),
        "size": r.size,
        "effective_diameter": r.effective_diameter(),
        "depth": r.depth,
        "clearance": r.clearance,
        "clearance_source": r.clearance_source,
        "notes": [
            tf("Teardrop hole Ø {0} mm ({1}×) with 45° support-free roof.", &[&decimal(r.effective_diameter(), 2), &r.picks.len()]),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_teardrop_hole() {
        let p = json!({
            "faces": [{"type": "face", "body": "Body1", "index": 0, "point": [0.0, 0.0, 0.0]}],
            "size": "M4",
            "depth": 15.0
        });
        let r = request(&p, Some(0.2)).unwrap();
        assert!((r.effective_diameter() - 4.7).abs() < 1e-6);
        let (u, v) = rotate_frame([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
        assert_eq!(cylinder_call(&r, &r.picks[0], [0.0, 1.0, 0.0])["operation"], "cut");
        assert!(chamfer_call(&r, &r.picks[0], [0.0, 1.0, 0.0]).is_some());
        let sk = roof_sketch_call(&r.picks[0], u, v);
        assert_eq!(sk["name"], "Teardrop roof");
        assert_eq!(roof_line_call(&r, &json!(1))["closed"], true);
        assert_eq!(roof_extrude_call(&r, "Body1", &json!(1))["operation"], "cut");
        assert_eq!(reply(&r)["count"], 1);
    }
}
