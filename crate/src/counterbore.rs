//! Overhanging counterbored screw holes with a 1-layer sacrificial bridge membrane so the
//! counterbore prints completely support-free and can be punched through after printing.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, tf};
use crate::label::rounded;
use crate::nut::{Pick, parse_picks};

const DEFAULT_SIZE: &str = "M4";
const CUSTOM: &str = "custom";
pub const DEFAULT_CLEARANCE: f64 = 0.2;

/// DIN 912 socket-head cap screw: (size, head_diameter, head_height, shank_clearance_d)
pub const DIN912: &[(&str, f64, f64, f64)] = &[
    ("M2", 3.8, 2.0, 2.2),
    ("M2.5", 4.5, 2.5, 2.7),
    ("M3", 5.5, 3.0, 3.2),
    ("M4", 7.0, 4.0, 4.3),
    ("M5", 8.5, 5.0, 5.3),
    ("M6", 10.0, 6.0, 6.4),
    ("M8", 13.0, 8.0, 8.4),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub picks: Vec<Pick>,
    pub size: String,
    pub head_diameter: f64,
    pub shank_diameter: f64,
    pub head_depth: f64,
    pub total_depth: f64,
    pub layer_height: f64,
    pub clearance: f64,
    pub clearance_source: &'static str,
}

impl Request {
    pub fn eff_head_d(&self) -> f64 {
        round(self.head_diameter + 2.0 * self.clearance)
    }

    pub fn eff_shank_d(&self) -> f64 {
        round(self.shank_diameter + 2.0 * self.clearance)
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
    let head_d_in = number(params, "head_diameter", 0.0, (0.0, 60.0))?;
    let shank_d_in = number(params, "shank_diameter", 0.0, (0.0, 50.0))?;
    let head_depth_in = number(params, "head_depth", 0.0, (0.0, 40.0))?;

    let (head_diameter, head_depth, shank_diameter) = if size == CUSTOM {
        if head_d_in <= 0.0 || shank_d_in <= 0.0 || head_depth_in <= 0.0 {
            return Err(field("head_diameter", "custom counterbore requires head_diameter, shank_diameter, and head_depth above 0"));
        }
        if head_d_in <= shank_d_in {
            return Err(field("head_diameter", "must be larger than shank_diameter"));
        }
        (head_d_in, head_depth_in, shank_d_in)
    } else if let Some((_, hd, hh, sd)) = DIN912.iter().find(|(s, _, _, _)| *s == size) {
        (
            if head_d_in > 0.0 { head_d_in } else { *hd },
            if head_depth_in > 0.0 { head_depth_in } else { *hh + 0.4 },
            if shank_d_in > 0.0 { shank_d_in } else { *sd },
        )
    } else {
        return Err(field("size", "unknown screw size"));
    };

    let total_depth = number(params, "total_depth", 20.0, (2.0, 200.0))?;
    let layer_height = number(params, "layer_height", 0.2, (0.1, 0.6))?;
    if total_depth <= head_depth + layer_height + 0.5 {
        return Err(field("total_depth", "must be deeper than head_depth + layer_height + 0.5 mm"));
    }

    let cl_in = number(params, "clearance", -1.0, (-1.0, 2.0))?;
    let (clearance, clearance_source) = if cl_in >= 0.0 {
        (cl_in, "parameter")
    } else if let Some(s) = saved_clearance.filter(|c| *c >= 0.0 && *c <= 2.0) {
        (s, "saved")
    } else {
        (DEFAULT_CLEARANCE, "default")
    };

    Ok(Request {
        picks,
        size: size.to_string(),
        head_diameter,
        shank_diameter,
        head_depth,
        total_depth,
        layer_height,
        clearance,
        clearance_source,
    })
}

pub fn head_cut_call(r: &Request, pick: &Pick, n: [f64; 3]) -> Value {
    let base = [
        pick.point[0] + n[0] * 0.2,
        pick.point[1] + n[1] * 0.2,
        pick.point[2] + n[2] * 0.2,
    ];
    json!({
        "base": rounded(base),
        "axis": rounded([-n[0], -n[1], -n[2]]),
        "diameter": r.eff_head_d(),
        "height": round(r.head_depth + 0.2),
        "operation": "cut",
        "targets": [&pick.body],
    })
}

pub fn shank_cut_call(r: &Request, pick: &Pick, n: [f64; 3]) -> Value {
    let start_offset = r.head_depth + r.layer_height;
    let base = [
        pick.point[0] - n[0] * start_offset,
        pick.point[1] - n[1] * start_offset,
        pick.point[2] - n[2] * start_offset,
    ];
    json!({
        "base": rounded(base),
        "axis": rounded([-n[0], -n[1], -n[2]]),
        "diameter": r.eff_shank_d(),
        "height": round(r.total_depth - start_offset),
        "operation": "cut",
        "targets": [&pick.body],
    })
}

pub fn reply(r: &Request) -> Value {
    json!({
        "count": r.picks.len(),
        "size": r.size,
        "head_diameter": r.eff_head_d(),
        "shank_diameter": r.eff_shank_d(),
        "head_depth": r.head_depth,
        "bridge_layer_mm": r.layer_height,
        "clearance": r.clearance,
        "clearance_source": r.clearance_source,
        "notes": [
            tf("Counterbore with {0} mm sacrificial bridge membrane ({1}×). Punch or drill through after printing.", &[&decimal(r.layer_height, 2), &r.picks.len()]),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_counterbore_bridge() {
        let p = json!({
            "faces": [{"type": "face", "body": "Body1", "index": 0, "point": [0.0, 0.0, 0.0]}],
            "size": "M4",
            "total_depth": 16.0,
            "layer_height": 0.2
        });
        let r = request(&p, Some(0.2)).unwrap();
        assert!((r.eff_head_d() - 7.4).abs() < 1e-6);
        assert!((r.eff_shank_d() - 4.7).abs() < 1e-6);
        assert!((r.head_depth - 4.4).abs() < 1e-6);
        assert_eq!(head_cut_call(&r, &r.picks[0], [0.0, 0.0, 1.0])["operation"], "cut");
        assert_eq!(shank_cut_call(&r, &r.picks[0], [0.0, 0.0, 1.0])["operation"], "cut");
        assert_eq!(reply(&r)["count"], 1);
    }
}
