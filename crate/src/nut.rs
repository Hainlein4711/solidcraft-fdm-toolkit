//! Captive nut pockets: cuts hex (DIN 934) or square (DIN 562) nut pockets into flat faces,
//! optionally with a concentric screw clearance bore and a sacrificial print-bridge layer.
//! Pure planning without host calls, so it can be tested natively.

use serde_json::{Value, json};

use crate::bottom::vec3;
use crate::heat_set::{PlanError, field, screw_clearance_diameter};
use crate::i18n::{decimal, tf};
use crate::label::rounded;

const DEFAULT_SIZE: &str = "M3";
const CUSTOM: &str = "custom";
pub const DEFAULT_CLEARANCE: f64 = 0.2;

const FLATS_RANGE: (f64, f64) = (0.0, 80.0);
const HEIGHT_RANGE: (f64, f64) = (0.0, 40.0);
const EXTRA_RANGE: (f64, f64) = (0.0, 40.0);
const CLEARANCE_RANGE: (f64, f64) = (0.0, 2.0);
const ANGLE_RANGE: (f64, f64) = (0.0, 360.0);
const SCREW_DEPTH_RANGE: (f64, f64) = (0.0, 200.0);
const BRIDGE_RANGE: (f64, f64) = (0.0, 1.0);
const SLOT_OFFSET_RANGE: (f64, f64) = (0.5, 100.0);
const SLOT_LENGTH_RANGE: (f64, f64) = (2.0, 200.0);
const MAX_POCKETS: usize = 64;

/// (size, across_flats_mm, height_mm) for DIN 934 hex nuts.
pub const HEX_NUTS: &[(&str, f64, f64)] = &[
    ("M2", 4.0, 1.6),
    ("M2.5", 5.0, 2.0),
    ("M3", 5.5, 2.4),
    ("M4", 7.0, 3.2),
    ("M5", 8.0, 4.0),
    ("M6", 10.0, 5.0),
    ("M8", 13.0, 6.5),
];

/// (size, across_flats_mm, height_mm) for DIN 562 thin square nuts.
pub const SQUARE_NUTS: &[(&str, f64, f64)] = &[
    ("M2", 4.0, 1.2),
    ("M2.5", 5.0, 1.6),
    ("M3", 5.5, 1.8),
    ("M4", 7.0, 2.2),
    ("M5", 8.0, 2.7),
    ("M6", 10.0, 3.2),
    ("M8", 13.0, 4.0),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NutType {
    Hex,
    Square,
}

impl NutType {
    pub fn sides(self) -> u64 {
        match self {
            NutType::Hex => 6,
            NutType::Square => 4,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            NutType::Hex => "hex",
            NutType::Square => "square",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub body: String,
    pub index: u64,
    pub point: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub picks: Vec<Pick>,
    pub size: String,
    pub nut_type: NutType,
    pub across_flats: f64,
    pub nut_height: f64,
    pub extra_depth: f64,
    pub clearance: f64,
    pub clearance_source: &'static str,
    pub angle: f64,
    pub screw_depth: f64,
    pub bridge_layer: f64,
}

impl Request {
    pub fn pocket_depth(&self) -> f64 {
        round(self.nut_height + self.extra_depth)
    }

    pub fn effective_flats(&self) -> f64 {
        round(self.across_flats + 2.0 * self.clearance)
    }

    pub fn screw_diameter(&self) -> f64 {
        screw_clearance_diameter(&self.size, self.across_flats * 0.55)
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

pub fn table_dims(size: &str, nut_type: NutType) -> Option<(f64, f64)> {
    let table = match nut_type {
        NutType::Hex => HEX_NUTS,
        NutType::Square => SQUARE_NUTS,
    };
    table
        .iter()
        .find(|(s, _, _)| *s == size)
        .map(|(_, f, h)| (*f, *h))
}

pub fn known_size(size: &str) -> bool {
    size == CUSTOM || HEX_NUTS.iter().any(|(s, _, _)| *s == size)
}

pub fn request(params: &Value, saved_clearance: Option<f64>) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let size = match params.get("size") {
        None | Some(Value::Null) => DEFAULT_SIZE,
        Some(v) => v.as_str().ok_or_else(|| field("size", "must be text"))?,
    };
    if !known_size(size) {
        return Err(field("size", tf("unknown size `{0}`", &[&size])));
    }
    let nut_type = match params.get("nut_type") {
        None | Some(Value::Null) => NutType::Hex,
        Some(v) => match v.as_str() {
            Some("hex") => NutType::Hex,
            Some("square") => NutType::Square,
            _ => return Err(field("nut_type", "must be `hex` or `square`")),
        },
    };
    let table = table_dims(size, nut_type);
    let flats_in = number(params, "across_flats", 0.0, FLATS_RANGE)?;
    let across_flats = if flats_in > 0.0 {
        flats_in
    } else if let Some((f, _)) = table {
        f
    } else {
        return Err(field(
            "across_flats",
            "a custom size needs an across-flats width above 0",
        ));
    };

    let height_in = number(params, "nut_height", 0.0, HEIGHT_RANGE)?;
    let nut_height = if height_in > 0.0 {
        height_in
    } else if let Some((_, h)) = table {
        h
    } else {
        return Err(field(
            "nut_height",
            "a custom size needs a nut height above 0",
        ));
    };

    let extra_depth = number(params, "extra_depth", 0.4, EXTRA_RANGE)?;
    let clearance_in = number(params, "clearance", 0.0, CLEARANCE_RANGE)?;
    let (clearance, clearance_source) = if clearance_in > 0.0 {
        (clearance_in, "parameter")
    } else if let Some(saved) = saved_clearance.filter(|c| *c > 0.0 && *c <= CLEARANCE_RANGE.1) {
        (saved, "saved")
    } else {
        (DEFAULT_CLEARANCE, "default")
    };
    let angle = number(params, "angle", 0.0, ANGLE_RANGE)?;
    let screw_depth = number(params, "screw_depth", 0.0, SCREW_DEPTH_RANGE)?;
    let bridge_layer = number(params, "bridge_layer", 0.0, BRIDGE_RANGE)?;

    let pocket_depth = round(nut_height + extra_depth);
    if pocket_depth <= 0.0 {
        return Err(field("extra_depth", "pocket depth must be above 0"));
    }
    if screw_depth > 0.0 && screw_depth <= pocket_depth + bridge_layer {
        return Err(field(
            "screw_depth",
            tf(
                "must be deeper than pocket plus bridge ({0} mm)",
                &[&decimal(pocket_depth + bridge_layer, 2)],
            ),
        ));
    }

    let faces = params
        .get("faces")
        .and_then(Value::as_array)
        .ok_or_else(|| field("faces", "pick at least one point on a face"))?;
    if faces.is_empty() {
        return Err(field("faces", "pick at least one point on a face"));
    }
    if faces.len() > MAX_POCKETS {
        return Err(field("faces", "at most 64 pockets at once"));
    }
    let mut picks = Vec::with_capacity(faces.len());
    for pick in faces {
        if pick.get("type").and_then(Value::as_str) != Some("face") {
            return Err(field("faces", "pick faces only"));
        }
        let body = pick
            .get("body")
            .and_then(Value::as_str)
            .filter(|b| !b.is_empty())
            .ok_or_else(|| field("faces", "the selection has no valid body"))?;
        let index = pick
            .get("index")
            .and_then(Value::as_u64)
            .ok_or_else(|| field("faces", "the selection has no valid face"))?;
        let point =
            vec3(pick.get("point")).ok_or_else(|| field("faces", "the selection has no valid point"))?;
        picks.push(Pick {
            body: body.to_string(),
            index,
            point,
        });
    }

    Ok(Request {
        picks,
        size: size.to_string(),
        nut_type,
        across_flats,
        nut_height,
        extra_depth,
        clearance,
        clearance_source,
        angle,
        screw_depth,
        bridge_layer,
    })
}

pub fn sketch_call(pick: &Pick, x: [f64; 3], y: [f64; 3]) -> Value {
    json!({
        "plane": {
            "origin": rounded(pick.point),
            "x_dir": rounded(x),
            "y_dir": rounded(y),
        },
        "name": "Nut pocket",
    })
}

pub fn polygon_call(r: &Request, sketch: &Value) -> Value {
    json!({
        "center": [0.0, 0.0],
        "diameter": r.effective_flats(),
        "sides": r.nut_type.sides(),
        "angle": r.angle,
        "sketch": sketch,
    })
}

pub fn extrude_call(r: &Request, body: &str, sketch: &Value) -> Value {
    json!({
        "sketch": sketch,
        "distance": r.pocket_depth(),
        "direction": "negative",
        "operation": "cut",
        "targets": [body],
    })
}

pub fn screw_cut_call(r: &Request, pick: &Pick, n: [f64; 3]) -> Option<Value> {
    if r.screw_depth <= 0.0 {
        return None;
    }
    let pocket = r.pocket_depth();
    let (offset, height) = if r.bridge_layer > 0.0 {
        (
            pocket + r.bridge_layer,
            r.screw_depth - pocket - r.bridge_layer,
        )
    } else {
        let overlap = (0.2_f64).min(pocket * 0.5);
        (pocket - overlap, r.screw_depth - pocket + overlap)
    };
    let base = [
        pick.point[0] - n[0] * offset,
        pick.point[1] - n[1] * offset,
        pick.point[2] - n[2] * offset,
    ];
    let axis = [-n[0], -n[1], -n[2]];
    Some(json!({
        "base": rounded(base),
        "axis": rounded(axis),
        "diameter": r.screw_diameter(),
        "height": round(height),
        "operation": "cut",
        "targets": [&pick.body],
    }))
}

pub fn reply(r: &Request) -> Value {
    let mut out = json!({
        "pockets": r.picks.len(),
        "size": r.size,
        "nut_type": r.nut_type.as_str(),
        "across_flats": r.across_flats,
        "effective_flats": r.effective_flats(),
        "pocket_depth": r.pocket_depth(),
        "clearance": r.clearance,
        "clearance_source": r.clearance_source,
    });
    if r.screw_depth > 0.0 {
        out["screw_depth"] = json!(r.screw_depth);
        out["screw_diameter"] = json!(r.screw_diameter());
        if r.bridge_layer > 0.0 {
            out["bridge_layer"] = json!(r.bridge_layer);
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlotRequest {
    pub picks: Vec<Pick>,
    pub size: String,
    pub nut_type: NutType,
    pub across_flats: f64,
    pub nut_height: f64,
    pub clearance: f64,
    pub clearance_source: &'static str,
    pub slot_offset: f64,
    pub slot_length: f64,
    pub angle: f64,
    pub screw_depth: f64,
    pub bridge_layer: f64,
}

impl SlotRequest {
    pub fn effective_flats(&self) -> f64 {
        round(self.across_flats + 2.0 * self.clearance)
    }

    pub fn slot_height(&self) -> f64 {
        round(self.nut_height + 2.0 * self.clearance)
    }

    pub fn screw_diameter(&self) -> f64 {
        screw_clearance_diameter(&self.size, self.across_flats * 0.55)
    }
}

pub(crate) fn parse_picks(params: &Value, max_err: &'static str) -> Result<Vec<Pick>, PlanError> {
    let faces = params
        .get("faces")
        .and_then(Value::as_array)
        .ok_or_else(|| field("faces", "pick at least one point on a face"))?;
    if faces.is_empty() {
        return Err(field("faces", "pick at least one point on a face"));
    }
    if faces.len() > MAX_POCKETS {
        return Err(field("faces", max_err));
    }
    let mut picks = Vec::with_capacity(faces.len());
    for pick in faces {
        if pick.get("type").and_then(Value::as_str) != Some("face") {
            return Err(field("faces", "pick faces only"));
        }
        let body = pick
            .get("body")
            .and_then(Value::as_str)
            .filter(|b| !b.is_empty())
            .ok_or_else(|| field("faces", "the selection has no valid body"))?;
        let index = pick
            .get("index")
            .and_then(Value::as_u64)
            .ok_or_else(|| field("faces", "the selection has no valid face"))?;
        let point = vec3(pick.get("point"))
            .ok_or_else(|| field("faces", "the selection has no valid point"))?;
        picks.push(Pick {
            body: body.to_string(),
            index,
            point,
        });
    }
    Ok(picks)
}

fn parse_nut_dims(
    params: &Value,
    saved_clearance: Option<f64>,
) -> Result<(String, NutType, f64, f64, f64, &'static str), PlanError> {
    let size = match params.get("size") {
        None | Some(Value::Null) => DEFAULT_SIZE,
        Some(v) => v.as_str().ok_or_else(|| field("size", "must be text"))?,
    };
    if !known_size(size) {
        return Err(field("size", tf("unknown size `{0}`", &[&size])));
    }
    let nut_type = match params.get("nut_type") {
        None | Some(Value::Null) => NutType::Hex,
        Some(v) => match v.as_str() {
            Some("hex") => NutType::Hex,
            Some("square") => NutType::Square,
            _ => return Err(field("nut_type", "must be `hex` or `square`")),
        },
    };
    let table = table_dims(size, nut_type);
    let flats_in = number(params, "across_flats", 0.0, FLATS_RANGE)?;
    let across_flats = if flats_in > 0.0 {
        flats_in
    } else if let Some((f, _)) = table {
        f
    } else {
        return Err(field(
            "across_flats",
            "a custom size needs an across-flats width above 0",
        ));
    };
    let height_in = number(params, "nut_height", 0.0, HEIGHT_RANGE)?;
    let nut_height = if height_in > 0.0 {
        height_in
    } else if let Some((_, h)) = table {
        h
    } else {
        return Err(field(
            "nut_height",
            "a custom size needs a nut height above 0",
        ));
    };
    let clearance_in = number(params, "clearance", 0.0, CLEARANCE_RANGE)?;
    let (clearance, clearance_source) = if clearance_in > 0.0 {
        (clearance_in, "parameter")
    } else if let Some(saved) = saved_clearance.filter(|c| *c > 0.0 && *c <= CLEARANCE_RANGE.1) {
        (saved, "saved")
    } else {
        (DEFAULT_CLEARANCE, "default")
    };
    Ok((
        size.to_string(),
        nut_type,
        across_flats,
        nut_height,
        clearance,
        clearance_source,
    ))
}

pub fn slot_request(params: &Value, saved_clearance: Option<f64>) -> Result<SlotRequest, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let (size, nut_type, across_flats, nut_height, clearance, clearance_source) =
        parse_nut_dims(params, saved_clearance)?;
    let slot_offset = number(params, "slot_offset", 4.0, SLOT_OFFSET_RANGE)?;
    let slot_length = number(params, "slot_length", 15.0, SLOT_LENGTH_RANGE)?;
    let angle = number(params, "slide_direction", 0.0, ANGLE_RANGE)?;
    let screw_depth = number(params, "slot_screw_depth", 12.0, SCREW_DEPTH_RANGE)?;
    let bridge_layer = number(params, "bridge_layer", 0.0, BRIDGE_RANGE)?;

    let effective_half = round((across_flats + 2.0 * clearance) / 2.0);
    if slot_length <= effective_half {
        return Err(field(
            "slot_length",
            tf(
                "must be longer than half the nut width ({0} mm)",
                &[&decimal(effective_half, 2)],
            ),
        ));
    }
    if screw_depth > 0.0 && screw_depth < slot_offset {
        return Err(field(
            "slot_screw_depth",
            tf(
                "must reach at least to the nut slot ({0} mm)",
                &[&decimal(slot_offset, 2)],
            ),
        ));
    }
    if bridge_layer > 0.0 && screw_depth > 0.0 && bridge_layer >= slot_offset {
        return Err(field(
            "bridge_layer",
            tf(
                "must be smaller than slot offset ({0} mm)",
                &[&decimal(slot_offset, 2)],
            ),
        ));
    }

    let picks = parse_picks(params, "at most 64 slots at once")?;
    Ok(SlotRequest {
        picks,
        size,
        nut_type,
        across_flats,
        nut_height,
        clearance,
        clearance_source,
        slot_offset,
        slot_length,
        angle,
        screw_depth,
        bridge_layer,
    })
}

/// Rotates `(x, y)` around `n = x × y` by `angle_deg` so `u × v = n` is preserved.
pub fn rotated_frame(x: [f64; 3], y: [f64; 3], angle_deg: f64) -> ([f64; 3], [f64; 3]) {
    let rad = angle_deg.to_radians();
    let (s, c) = (rad.sin(), rad.cos());
    let u = [
        x[0] * c + y[0] * s,
        x[1] * c + y[1] * s,
        x[2] * c + y[2] * s,
    ];
    let v = [
        -x[0] * s + y[0] * c,
        -x[1] * s + y[1] * c,
        -x[2] * s + y[2] * c,
    ];
    (u, v)
}

/// Closed CCW 2D profile for a side-insertion nut slot along `+u` starting at `[0, 0]`.
pub fn slot_points(r: &SlotRequest) -> Vec<[f64; 2]> {
    let w = r.effective_flats() / 2.0;
    let l = r.slot_length;
    match r.nut_type {
        NutType::Square => vec![
            [round(-w), round(-w)],
            [round(l), round(-w)],
            [round(l), round(w)],
            [round(-w), round(w)],
        ],
        NutType::Hex => {
            let a = w / 3.0_f64.sqrt();
            vec![
                [round(-2.0 * a), 0.0],
                [round(-a), round(-w)],
                [round(l), round(-w)],
                [round(l), round(w)],
                [round(-a), round(w)],
            ]
        }
    }
}

pub fn slot_sketch_call(
    pick: &Pick,
    n: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    slot_offset: f64,
) -> Value {
    let origin = [
        pick.point[0] - n[0] * slot_offset,
        pick.point[1] - n[1] * slot_offset,
        pick.point[2] - n[2] * slot_offset,
    ];
    json!({
        "plane": {
            "origin": rounded(origin),
            "x_dir": rounded(u),
            "y_dir": rounded(v),
        },
        "name": "Nut slot",
    })
}

pub fn slot_line_call(r: &SlotRequest, sketch: &Value) -> Value {
    json!({
        "points": slot_points(r),
        "closed": true,
        "sketch": sketch,
    })
}

pub fn slot_extrude_call(r: &SlotRequest, body: &str, sketch: &Value) -> Value {
    json!({
        "sketch": sketch,
        "distance": r.slot_height(),
        "direction": "negative",
        "operation": "cut",
        "targets": [body],
    })
}

pub fn slot_screw_calls(r: &SlotRequest, pick: &Pick, n: [f64; 3]) -> Vec<(&'static str, Value)> {
    if r.screw_depth <= 0.0 {
        return Vec::new();
    }
    let diam = r.screw_diameter();
    if r.bridge_layer <= 0.0 {
        return vec![(
            "solid.hole",
            json!({
                "position": rounded(pick.point),
                "diameter": diam,
                "depth": r.screw_depth,
                "targets": [&pick.body],
            }),
        )];
    }
    let mut calls = vec![(
        "solid.hole",
        json!({
            "position": rounded(pick.point),
            "diameter": diam,
            "depth": round(r.slot_offset - r.bridge_layer),
            "targets": [&pick.body],
        }),
    )];
    let lower_start = r.slot_offset + r.slot_height() + r.bridge_layer;
    if r.screw_depth > lower_start {
        let base = [
            pick.point[0] - n[0] * lower_start,
            pick.point[1] - n[1] * lower_start,
            pick.point[2] - n[2] * lower_start,
        ];
        let axis = [-n[0], -n[1], -n[2]];
        calls.push((
            "solid.cylinder",
            json!({
                "base": rounded(base),
                "axis": rounded(axis),
                "diameter": diam,
                "height": round(r.screw_depth - lower_start),
                "operation": "cut",
                "targets": [&pick.body],
            }),
        ));
    }
    calls
}

pub fn slot_reply(r: &SlotRequest) -> Value {
    let mut out = json!({
        "slots": r.picks.len(),
        "size": r.size,
        "nut_type": r.nut_type.as_str(),
        "across_flats": r.across_flats,
        "effective_flats": r.effective_flats(),
        "slot_height": r.slot_height(),
        "slot_offset": r.slot_offset,
        "slot_length": r.slot_length,
        "clearance": r.clearance,
        "clearance_source": r.clearance_source,
    });
    if r.screw_depth > 0.0 {
        out["screw_depth"] = json!(r.screw_depth);
        out["screw_diameter"] = json!(r.screw_diameter());
        if r.bridge_layer > 0.0 {
            out["bridge_layer"] = json!(r.bridge_layer);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick() -> Value {
        json!({"type": "face", "body": "Block", "index": 4, "point": [10.0, 10.0, 20.0]})
    }

    #[test]
    fn hex_m3_defaults_with_saved_clearance() {
        let r = request(&json!({"faces": [pick()]}), Some(0.15)).expect("request");
        assert_eq!(r.nut_type, NutType::Hex);
        assert_eq!(r.across_flats, 5.5);
        assert_eq!(r.nut_height, 2.4);
        assert_eq!(r.pocket_depth(), 2.8);
        assert_eq!(r.effective_flats(), 5.8);
        assert_eq!(r.clearance_source, "saved");
        assert!(screw_cut_call(&r, &r.picks[0], [0.0, 0.0, 1.0]).is_none());
        let sk = sketch_call(&r.picks[0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert_eq!(sk["name"], "Nut pocket");
        let poly = polygon_call(&r, &json!("sk1"));
        assert_eq!(poly["sides"], 6);
        let ext = extrude_call(&r, "Block", &json!("sk1"));
        assert_eq!(ext["direction"], "negative");
        let rep = reply(&r);
        assert_eq!(rep["nut_type"], "hex");
    }

    #[test]
    fn square_nut_with_bridge_layer_leaves_gap() {
        let r = request(
            &json!({
                "faces": [pick()],
                "size": "M4",
                "nut_type": "square",
                "screw_depth": 12.0,
                "bridge_layer": 0.2,
            }),
            None,
        )
        .expect("request");
        assert_eq!(r.nut_type, NutType::Square);
        assert_eq!(r.pocket_depth(), 2.6);
        let cut = screw_cut_call(&r, &r.picks[0], [0.0, 0.0, 1.0]).expect("screw cut");
        assert_eq!(cut["base"], json!([10.0, 10.0, 17.2]));
        assert_eq!(cut["height"], 9.2);
        assert_eq!(cut["diameter"], 4.3);
    }

    #[test]
    fn hostile_params_never_panic() {
        for v in [
            json!(null),
            json!({"faces": []}),
            json!({"faces": [pick()], "size": "M99"}),
            json!({"faces": [pick()], "nut_type": "tri"}),
            json!({"faces": [pick()], "size": "custom"}),
            json!({"faces": [pick()], "size": "custom", "across_flats": 8.0}),
            json!({"faces": [pick()], "screw_depth": 2.0}),
            json!({"faces": [pick()], "clearance": -0.5}),
        ] {
            assert!(request(&v, None).is_err(), "{v}");
        }
    }

    #[test]
    fn hex_and_square_slot_planning() {
        let r = slot_request(
            &json!({"faces": [pick()], "slot_offset": 3.5, "slot_length": 12.0, "slot_screw_depth": 10.0}),
            Some(0.15),
        )
        .expect("hex slot");
        assert_eq!(r.nut_type, NutType::Hex);
        assert_eq!(r.effective_flats(), 5.8);
        assert_eq!(r.slot_height(), 2.7);
        assert_eq!(slot_points(&r).len(), 5);
        let (u, v) = rotated_frame([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 90.0);
        assert!((u[1] - 1.0).abs() < 1e-9 && (v[0] + 1.0).abs() < 1e-9);
        let sk = slot_sketch_call(&r.picks[0], [0.0, 0.0, 1.0], u, v, r.slot_offset);
        assert_eq!(sk["plane"]["origin"], json!([10.0, 10.0, 16.5]));
        assert_eq!(slot_line_call(&r, &json!("sk1"))["closed"], true);
        assert_eq!(slot_extrude_call(&r, "Block", &json!("sk1"))["distance"], 2.7);
        assert_eq!(slot_screw_calls(&r, &r.picks[0], [0.0, 0.0, 1.0]).len(), 1);
        assert_eq!(slot_reply(&r)["slots"], 1);

        let sq = slot_request(
            &json!({
                "faces": [pick()],
                "nut_type": "square",
                "slot_offset": 3.5,
                "slot_length": 12.0,
                "slot_screw_depth": 10.0,
                "bridge_layer": 0.2,
            }),
            None,
        )
        .expect("square slot with bridge");
        assert_eq!(slot_points(&sq).len(), 4);
        let calls = slot_screw_calls(&sq, &sq.picks[0], [0.0, 0.0, 1.0]);
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].1["depth"], 3.3);
        assert_eq!(calls[1].0, "solid.cylinder");
    }

    #[test]
    fn slot_hostile_params_never_panic() {
        for v in [
            json!(null),
            json!({"faces": []}),
            json!({"faces": [pick()], "size": "custom"}),
            json!({"faces": [pick()], "slot_length": 2.1}),
            json!({"faces": [pick()], "slot_offset": 4.0, "slot_screw_depth": 2.0}),
            json!({"faces": [pick()], "slot_offset": 0.5, "bridge_layer": 0.6}),
        ] {
            assert!(slot_request(&v, None).is_err(), "{v}");
        }
    }
}
