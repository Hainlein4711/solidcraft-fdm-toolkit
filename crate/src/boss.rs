//! Heat-set insert bosses: adds a cylindrical standoff boss with a 45° base flare on flat
//! faces and drills the matching heat-set insert hole into the top of each boss.
//! Pure planning without host calls, so it can be tested natively.

use serde_json::{Value, json};

use crate::bottom::vec3;
use crate::heat_set::{self, CUSTOM, DEFAULT_SIZE, PlanError, field};
use crate::i18n::{decimal, tf};
use crate::label::rounded;

const DIAMETER: (f64, f64) = (1.0, 50.0);
const LENGTH: (f64, f64) = (1.0, 60.0);
const RESERVE: (f64, f64) = (0.0, 20.0);
const CHAMFER: (f64, f64) = (0.0, 5.0);
const WALL: (f64, f64) = (0.8, 15.0);
const BOSS_HEIGHT: (f64, f64) = (0.0, 100.0);
const BASE_CHAMFER: (f64, f64) = (0.0, 10.0);
const MAX_BOSSES: usize = 64;
const OVERLAP: f64 = 0.2;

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
    pub hole_diameter: f64,
    pub hole_depth: f64,
    pub chamfer: f64,
    pub wall_thickness: f64,
    pub boss_diameter: f64,
    pub boss_height: f64,
    pub base_chamfer: f64,
}

fn round(x: f64) -> f64 {
    let r = (x * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

fn opt_number(
    params: &Value,
    key: &'static str,
    range: (f64, f64),
) -> Result<Option<f64>, PlanError> {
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

pub fn request(params: &Value, stored: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let size = match params.get("size") {
        None | Some(Value::Null) => DEFAULT_SIZE,
        Some(v) => v.as_str().ok_or_else(|| field("size", "must be text"))?,
    };
    if !heat_set::known_size(size) {
        return Err(field("size", tf("unknown size `{0}`", &[&size])));
    }
    let base = heat_set::defaults(size, stored);
    let hole_diameter = match params.get("hole_diameter") {
        Some(v) if v.as_f64() == Some(0.0) => None,
        _ => opt_number(params, "hole_diameter", DIAMETER)?,
    }
    .or(base.diameter)
    .ok_or_else(|| {
        field(
            "hole_diameter",
            if size == CUSTOM {
                "a custom size needs a hole diameter above 0"
            } else {
                "must be above 0"
            },
        )
    })?;

    let length = opt_number(params, "insert_length", LENGTH)?.unwrap_or(base.length);
    let reserve = opt_number(params, "depth_reserve", RESERVE)?.unwrap_or(base.reserve);
    let chamfer = opt_number(params, "chamfer", CHAMFER)?.unwrap_or(base.chamfer);
    let hole_depth = round(length + reserve);

    let wall_thickness = opt_number(params, "wall_thickness", WALL)?.unwrap_or(2.0);
    let boss_height_in = opt_number(params, "boss_height", BOSS_HEIGHT)?.unwrap_or(0.0);
    let boss_height = if boss_height_in > 0.0 {
        boss_height_in
    } else {
        round(hole_depth + 1.0)
    };
    let base_chamfer = opt_number(params, "base_chamfer", BASE_CHAMFER)?.unwrap_or(1.0);
    if base_chamfer >= boss_height {
        return Err(field(
            "base_chamfer",
            tf(
                "must be smaller than boss height ({0} mm)",
                &[&decimal(boss_height, 2)],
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
    if faces.len() > MAX_BOSSES {
        return Err(field("faces", "at most 64 bosses at once"));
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

    let boss_diameter = round(hole_diameter + 2.0 * wall_thickness);
    Ok(Request {
        picks,
        size: size.to_string(),
        hole_diameter,
        hole_depth,
        chamfer,
        wall_thickness,
        boss_diameter,
        boss_height,
        base_chamfer,
    })
}

pub fn cylinder_call(r: &Request, pick: &Pick, n: [f64; 3]) -> Value {
    let base = [
        pick.point[0] - n[0] * OVERLAP,
        pick.point[1] - n[1] * OVERLAP,
        pick.point[2] - n[2] * OVERLAP,
    ];
    json!({
        "base": rounded(base),
        "axis": rounded(n),
        "diameter": r.boss_diameter,
        "height": round(r.boss_height + OVERLAP),
        "operation": "join",
        "targets": [&pick.body],
    })
}

pub fn cone_call(r: &Request, pick: &Pick, n: [f64; 3]) -> Option<Value> {
    if r.base_chamfer <= 0.0 {
        return None;
    }
    let base = [
        pick.point[0] - n[0] * OVERLAP,
        pick.point[1] - n[1] * OVERLAP,
        pick.point[2] - n[2] * OVERLAP,
    ];
    Some(json!({
        "base": rounded(base),
        "axis": rounded(n),
        "diameter": round(r.boss_diameter + 2.0 * (r.base_chamfer + OVERLAP)),
        "top_diameter": r.boss_diameter,
        "height": round(r.base_chamfer + OVERLAP),
        "operation": "join",
        "targets": [&pick.body],
    }))
}

pub fn hole_call(r: &Request, pick: &Pick, n: [f64; 3]) -> Value {
    let top = [
        pick.point[0] + n[0] * r.boss_height,
        pick.point[1] + n[1] * r.boss_height,
        pick.point[2] + n[2] * r.boss_height,
    ];
    let mut call = json!({
        "position": rounded(top),
        "diameter": r.hole_diameter,
        "depth": r.hole_depth,
        "targets": [&pick.body],
    });
    if r.chamfer > 0.0 {
        call["type"] = json!("countersink");
        call["cs_diameter"] = json!(round(r.hole_diameter + 2.0 * r.chamfer));
        call["cs_angle"] = json!(90.0);
    }
    call
}

pub fn reply(r: &Request) -> Value {
    json!({
        "bosses": r.picks.len(),
        "size": r.size,
        "boss_diameter": r.boss_diameter,
        "boss_height": r.boss_height,
        "wall_thickness": r.wall_thickness,
        "base_chamfer": r.base_chamfer,
        "hole_diameter": r.hole_diameter,
        "hole_depth": r.hole_depth,
        "chamfer": r.chamfer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick() -> Value {
        json!({"type": "face", "body": "Block", "index": 4, "point": [10.0, 10.0, 20.0]})
    }

    #[test]
    fn m3_boss_defaults() {
        let r = request(&json!({"faces": [pick()]}), &json!({})).expect("request");
        assert_eq!(r.hole_diameter, 4.0);
        assert_eq!(r.boss_diameter, 8.0);
        assert_eq!(r.hole_depth, 7.0);
        assert_eq!(r.boss_height, 8.0);
        let cyl = cylinder_call(&r, &r.picks[0], [0.0, 0.0, 1.0]);
        assert_eq!(cyl["diameter"], 8.0);
        assert_eq!(cyl["height"], 8.2);
        let cone = cone_call(&r, &r.picks[0], [0.0, 0.0, 1.0]).expect("cone");
        assert_eq!(cone["top_diameter"], 8.0);
        let hole = hole_call(&r, &r.picks[0], [0.0, 0.0, 1.0]);
        assert_eq!(hole["position"], json!([10.0, 10.0, 28.0]));
        assert_eq!(hole["depth"], 7.0);
        let rep = reply(&r);
        assert_eq!(rep["bosses"], 1);
        assert_eq!(rep["boss_diameter"], 8.0);
    }

    #[test]
    fn hostile_params_never_panic() {
        for v in [
            json!(null),
            json!({"faces": []}),
            json!({"faces": [pick()], "wall_thickness": 0.3}),
            json!({"faces": [pick()], "size": "custom"}),
            json!({"faces": [pick()], "boss_height": 2.0, "base_chamfer": 3.0}),
        ] {
            assert!(request(&v, &json!({})).is_err(), "{v}");
        }
    }
}
