//! Flexures: springs and guides that bend instead of sliding, printed flat. Pure and testable
//! without the host.
//!
//! Two kinds, each a new body built from boxes beside the design, laid out in the XY plane and
//! `height` tall, so they print flat and bend within their layers:
//! - `serpentine`: a meander spring between two pads. `folds` blades along Y, `blade` thick,
//!   `gap` apart, joined at alternate ends; pulling the pads apart along X bends the blades.
//! - `parallel`: a parallel-blade guide. A fixed pad and a moving pad, `width` wide, joined by
//!   two blades along Y at the outer edges; the moving pad moves along X and stays parallel.
//!
//! Each blade bends as a beam whose ends cannot turn (guided). With E the material's modulus,
//! h the height, t the blade's thickness and L its length, one blade's stiffness is
//! E·h·t³/L³ and its strain at the root at a deflection δ is 3·t·δ/L². The serpentine's blades
//! act in series (k = E·h·t³/(n·L³)), the guide's two in parallel (k = 2·E·h·t³/L³). The reply
//! gives the stiffness and the travel at the allowed strain: estimates, since a printed part's
//! modulus depends on the filament, the infill and the print.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::t;

const BLADE_LENGTH: (f64, f64) = (5.0, 200.0);
const BLADE: (f64, f64) = (0.3, 5.0);
const GAP: (f64, f64) = (0.5, 20.0);
const FOLDS: (f64, f64) = (1.0, 30.0);
const PAD: (f64, f64) = (2.0, 50.0);
const HEIGHT: (f64, f64) = (1.0, 50.0);
const WIDTH: (f64, f64) = (5.0, 200.0);
const MODULUS: (f64, f64) = (100.0, 100_000.0);
const STRAIN: (f64, f64) = (0.5, 10.0);

pub const SPRING: &str = "Flexure spring";
pub const GUIDE: &str = "Flexure guide";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Serpentine,
    Parallel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub kind: Kind,
    pub blade_length: f64,
    pub blade: f64,
    pub gap: f64,
    pub folds: u32,
    pub pad: f64,
    pub height: f64,
    pub width: f64,
    /// MPa.
    pub modulus: f64,
    /// Per cent.
    pub max_strain: f64,
}

fn round(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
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
                    crate::i18n::tf("must be between {0} and {1}", &[&range.0, &range.1]),
                ))
            }
        }
    }
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let kind = match params.get("kind") {
        None | Some(Value::Null) => Kind::Serpentine,
        Some(v) => match v.as_str() {
            Some("serpentine") => Kind::Serpentine,
            Some("parallel") => Kind::Parallel,
            _ => return Err(field("kind", "must be `serpentine` or `parallel`")),
        },
    };
    let folds = number(params, "folds", 6.0, FOLDS)?;
    if folds.fract() != 0.0 {
        return Err(field("folds", "must be a whole number"));
    }
    let r = Request {
        kind,
        blade_length: number(params, "blade_length", 20.0, BLADE_LENGTH)?,
        blade: number(params, "blade", 0.9, BLADE)?,
        gap: number(params, "gap", 2.0, GAP)?,
        // within 1..=30, checked above
        folds: folds as u32,
        pad: number(params, "pad", 6.0, PAD)?,
        height: number(params, "height", 5.0, HEIGHT)?,
        width: number(params, "width", 20.0, WIDTH)?,
        modulus: number(params, "modulus", 2300.0, MODULUS)?,
        max_strain: number(params, "max_strain", 2.0, STRAIN)?,
    };
    if r.kind == Kind::Parallel && 2.0 * r.blade >= r.width {
        return Err(field(
            "width",
            "must be more than twice the blade thickness",
        ));
    }
    Ok(r)
}

/// One box, as `[x0, y0, x1, y1]` in the plane, `height` tall.
type Rect = [f64; 4];

/// The boxes of the flexure, from (0, 0) in the plane; they touch but do not overlap.
pub fn rects(r: &Request) -> Vec<Rect> {
    let (b, tk, g, p) = (r.blade_length, r.blade, r.gap, r.pad);
    match r.kind {
        Kind::Serpentine => {
            let n = r.folds as usize;
            let s = tk + g;
            let x = |i: usize| p + g + i as f64 * s;
            let mut out = vec![[0.0, -tk, p, b + tk]];
            for i in 0..n {
                out.push([x(i), 0.0, x(i) + tk, b]);
            }
            // connectors: pad to blade 0 at the bottom, then alternating, last to the right pad
            out.push([p, -tk, x(0) + tk, 0.0]);
            for i in 1..n {
                let (y0, y1) = if i % 2 == 1 { (b, b + tk) } else { (-tk, 0.0) };
                out.push([x(i - 1), y0, x(i) + tk, y1]);
            }
            let right = x(n - 1) + tk + g;
            let (y0, y1) = if n % 2 == 1 { (b, b + tk) } else { (-tk, 0.0) };
            out.push([x(n - 1), y0, right, y1]);
            out.push([right, -tk, right + p, b + tk]);
            out
        }
        Kind::Parallel => {
            let w = r.width;
            vec![
                [0.0, 0.0, w, p],
                [0.0, p, tk, p + b],
                [w - tk, p, w, p + b],
                [0.0, p + b, w, 2.0 * p + b],
            ]
        }
    }
}

/// The flexure's volume, for checking the boxes against a hand calculation.
#[cfg(test)]
pub fn volume(r: &Request) -> f64 {
    rects(r)
        .iter()
        .map(|q| (q[2] - q[0]) * (q[3] - q[1]) * r.height)
        .sum()
}

/// The `solid.box` calls, shifted to start at X = `at`, Y from the bottom pad's edge. The first
/// makes the body; the lib adds `operation: join` and the body's name to the others.
pub fn box_calls(r: &Request, at: f64) -> Vec<Value> {
    let rs = rects(r);
    let y_min = rs.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
    let name = match r.kind {
        Kind::Serpentine => SPRING,
        Kind::Parallel => GUIDE,
    };
    rs.iter()
        .enumerate()
        .map(|(i, q)| {
            let mut call = json!({
                "length": round(q[2] - q[0]),
                "width": round(q[3] - q[1]),
                "height": r.height,
                "corner": [round(at + q[0]), round(q[1] - y_min), 0.0],
            });
            if i == 0 {
                call["body_name"] = json!(name);
            } else {
                call["operation"] = json!("join");
            }
            call
        })
        .collect()
}

/// Stiffness along the motion, N/mm.
pub fn stiffness(r: &Request) -> f64 {
    let blade = r.modulus * r.height * r.blade.powi(3) / r.blade_length.powi(3);
    match r.kind {
        Kind::Serpentine => blade / f64::from(r.folds),
        Kind::Parallel => 2.0 * blade,
    }
}

/// Travel at the allowed strain, mm.
pub fn travel(r: &Request) -> f64 {
    let per_blade = r.max_strain / 100.0 * r.blade_length.powi(2) / (3.0 * r.blade);
    match r.kind {
        Kind::Serpentine => f64::from(r.folds) * per_blade,
        Kind::Parallel => per_blade,
    }
}

pub fn reply(r: &Request, body: &str) -> Value {
    let k = stiffness(r);
    let d = travel(r);
    let mut notes = vec![t(
        "Print flat as laid out, so the blades bend within their layers. Stiffness and travel are estimates for the modulus given; check them on a print.",
    )];
    if r.blade < 0.8 {
        notes.push(t(
            "Blades thinner than two lines may print with gaps; set the blade to a whole number of your slicer's lines.",
        ));
    }
    json!({
        "body": body,
        "kind": match r.kind { Kind::Serpentine => "serpentine", Kind::Parallel => "parallel" },
        "stiffness_n_per_mm": (k * 1000.0).round() / 1000.0,
        "travel_mm": (d * 100.0).round() / 100.0,
        "force_n": (k * d * 100.0).round() / 100.0,
        "notes": notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn serpentine() -> Request {
        request(&json!({})).expect("request")
    }

    #[test]
    fn requests() {
        let r = serpentine();
        assert_eq!(r.kind, Kind::Serpentine);
        assert_eq!(
            (r.blade_length, r.blade, r.gap, r.folds, r.pad, r.height),
            (20.0, 0.9, 2.0, 6, 6.0, 5.0)
        );
        let g = request(&json!({"kind": "parallel"})).expect("request");
        assert_eq!((g.kind, g.width), (Kind::Parallel, 20.0));
        for (k, v) in [
            ("kind", json!("coil")),
            ("folds", json!(2.5)),
            ("folds", json!(0)),
            ("blade", json!(9)),
            ("modulus", json!(-1)),
        ] {
            assert!(request(&json!({ k: v.clone() })).is_err(), "{k} {v}");
        }
        assert!(request(&json!({"kind": "parallel", "width": 5, "blade": 3})).is_err());
    }

    fn overlap(a: &Rect, b: &Rect) -> bool {
        a[0] < b[2] - 1e-9 && b[0] < a[2] - 1e-9 && a[1] < b[3] - 1e-9 && b[1] < a[3] - 1e-9
    }

    #[test]
    fn serpentine_boxes_touch_without_overlap() {
        for folds in [1, 2, 5, 6] {
            let mut r = serpentine();
            r.folds = folds;
            let rs = rects(&r);
            assert_eq!(rs.len(), 2 * folds as usize + 3);
            for (i, a) in rs.iter().enumerate() {
                for b in &rs[i + 1..] {
                    assert!(!overlap(a, b), "{folds}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn volumes_by_hand() {
        // 6 folds, t 0.9, g 2, L 20, pad 6, h 5:
        // pads 2 · 6 · 21.8, blades 6 · 0.9 · 20, connectors 0.9 · (2 · 2.9 + 5 · 3.8)
        let r = serpentine();
        let area = 2.0 * 6.0 * 21.8 + 6.0 * 0.9 * 20.0 + 0.9 * (2.0 * 2.9 + 5.0 * 3.8);
        assert!((volume(&r) - 5.0 * area).abs() < 1e-9);
        // guide: 2 pads 20 · 6, 2 blades 0.9 · 20
        let g = request(&json!({"kind": "parallel"})).expect("request");
        assert!((volume(&g) - 5.0 * (2.0 * 20.0 * 6.0 + 2.0 * 0.9 * 20.0)).abs() < 1e-9);
    }

    #[test]
    fn calls_start_beside_the_design() {
        let r = serpentine();
        let calls = box_calls(&r, 50.0);
        assert_eq!(calls.len(), 15);
        assert_eq!(calls[0]["body_name"], SPRING);
        assert_eq!(calls[0]["corner"], json!([50.0, 0.0, 0.0]));
        assert_eq!(calls[1]["operation"], "join");
        // blade 0 at x = 6 + 2, y from 0.9 (the bottom connector's thickness)
        assert_eq!(calls[1]["corner"], json!([58.0, 0.9, 0.0]));
    }

    #[test]
    fn stiffness_and_travel() {
        let r = serpentine();
        // E h t³ / (n L³) = 2300 · 5 · 0.729 / (6 · 8000)
        assert!((stiffness(&r) - 2300.0 * 5.0 * 0.729 / 48000.0).abs() < 1e-12);
        // n · ε L² / (3 t) = 6 · 0.02 · 400 / 2.7
        assert!((travel(&r) - 6.0 * 0.02 * 400.0 / 2.7).abs() < 1e-12);
        let g = request(&json!({"kind": "parallel"})).expect("request");
        assert!((stiffness(&g) - 2.0 * 2300.0 * 5.0 * 0.729 / 8000.0).abs() < 1e-12);
        assert!((travel(&g) - 0.02 * 400.0 / 2.7).abs() < 1e-12);
        let rep = reply(&r, SPRING);
        assert_eq!(rep["stiffness_n_per_mm"], 0.175);
        assert_eq!(rep["travel_mm"], 17.78);
        assert_eq!(rep["notes"].as_array().map(Vec::len), Some(1));
        let mut thin = r.clone();
        thin.blade = 0.45;
        assert_eq!(
            reply(&thin, SPRING)["notes"].as_array().map(Vec::len),
            Some(2)
        );
    }
}
