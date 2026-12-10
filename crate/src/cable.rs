//! Cable channel: a U-shaped channel with a press-on lid, cable exits and screw holes, made as new
//! bodies beside the design. Pure and testable without the host.
//!
//! The channel runs along X from the origin it is given, its floor on Z = 0, open at the top:
//! a floor `base` thick and two walls `wall` thick round an inside `inner_width` × `inner_height`.
//! Cable exits are slots `exit_width` wide through both walls, from the top down to the floor,
//! every `exit_pitch`, centred along the channel. Screw holes go through the floor on its centre
//! line every `hole_pitch`. The lid is a separate body beside the channel, printed plate down: a
//! plate as wide as the channel with two lips that press between the walls, `fit` clear of them
//! on each side. Everything is built from boxes and cylinders, so the volumes are exact.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::{decimal, t, tf};

const LENGTH: (f64, f64) = (10.0, 1000.0);
const INNER: (f64, f64) = (3.0, 200.0);
const WALL: (f64, f64) = (0.8, 10.0);
const BASE: (f64, f64) = (0.8, 10.0);
const LID: (f64, f64) = (0.6, 10.0);
const LIP: (f64, f64) = (1.0, 50.0);
const FIT: (f64, f64) = (0.0, 1.0);
const PITCH: (f64, f64) = (0.0, 1000.0);
const EXIT: (f64, f64) = (2.0, 100.0);
const HOLE: (f64, f64) = (1.0, 20.0);
/// Gap between the channel and the lid beside it, mm.
const SPACING: f64 = 10.0;
/// Cut tools reach this far past the faces they cut, mm.
const OVERRUN: f64 = 1.0;

pub const CHANNEL: &str = "Cable channel";
pub const LID_NAME: &str = "Cable channel lid";

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub length: f64,
    pub inner_width: f64,
    pub inner_height: f64,
    pub wall: f64,
    pub base: f64,
    pub lid: bool,
    pub lid_thickness: f64,
    pub lip_height: f64,
    pub fit: f64,
    pub exit_pitch: f64,
    pub exit_width: f64,
    pub hole_pitch: f64,
    pub hole_diameter: f64,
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
    let lid = match params.get("lid") {
        None | Some(Value::Null) => true,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field("lid", "must be true or false"))?,
    };
    let r = Request {
        length: number(params, "length", 100.0, LENGTH)?,
        inner_width: number(params, "inner_width", 15.0, INNER)?,
        inner_height: number(params, "inner_height", 12.0, INNER)?,
        wall: number(params, "wall", 1.6, WALL)?,
        base: number(params, "base", 2.0, BASE)?,
        lid,
        lid_thickness: number(params, "lid_thickness", 1.6, LID)?,
        lip_height: number(params, "lip_height", 3.0, LIP)?,
        fit: number(params, "fit", 0.1, FIT)?,
        exit_pitch: number(params, "exit_pitch", 0.0, PITCH)?,
        exit_width: number(params, "exit_width", 6.0, EXIT)?,
        hole_pitch: number(params, "hole_pitch", 0.0, PITCH)?,
        hole_diameter: number(params, "hole_diameter", 3.4, HOLE)?,
    };
    if r.lid {
        if 2.0 * (r.fit + r.wall) + 1.0 > r.inner_width {
            return Err(field(
                "inner_width",
                "too narrow for the lid's lips: at least twice wall and fit, plus 1 mm",
            ));
        }
        if r.lip_height >= r.inner_height {
            return Err(field("lip_height", "must be lower than the inside"));
        }
    }
    if r.hole_pitch > 0.0 && r.hole_diameter + 2.0 > r.inner_width {
        return Err(field(
            "hole_diameter",
            "must leave 1 mm of floor on each side",
        ));
    }
    if r.exit_pitch > 0.0 && r.exit_pitch < r.exit_width + 2.0 * r.wall {
        return Err(field(
            "exit_pitch",
            "must leave wall between the exits: at least the exit width plus two walls",
        ));
    }
    Ok(r)
}

impl Request {
    pub fn outer_width(&self) -> f64 {
        self.inner_width + 2.0 * self.wall
    }

    pub fn outer_height(&self) -> f64 {
        self.base + self.inner_height
    }
}

/// Centres along the channel of features every `pitch`, as many as fit with `size`, centred.
pub fn centres(length: f64, pitch: f64, size: f64) -> Vec<f64> {
    if pitch <= 0.0 || size >= length {
        return Vec::new();
    }
    let n = ((length - size) / pitch).floor() as usize + 1;
    let first = (length - (n - 1) as f64 * pitch) / 2.0;
    (0..n).map(|k| round(first + k as f64 * pitch)).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Channel,
    Lid,
}

/// One host command. `creates`: the first command of a part, which makes its body; the others
/// join or cut that part (the lib adds its name as the target).
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub command: &'static str,
    pub params: Value,
    pub part: Part,
    pub creates: bool,
}

fn cuboid(part: Part, creates: bool, corner: [f64; 3], size: [f64; 3], op: Option<&str>) -> Step {
    let mut params = json!({
        "length": round(size[0]),
        "width": round(size[1]),
        "height": round(size[2]),
        "corner": corner.map(round),
    });
    if creates {
        params["body_name"] = json!(match part {
            Part::Channel => CHANNEL,
            Part::Lid => LID_NAME,
        });
    }
    if let Some(op) = op {
        params["operation"] = json!(op);
    }
    Step {
        command: "solid.box",
        params,
        part,
        creates,
    }
}

pub fn steps(r: &Request, at: f64) -> Vec<Step> {
    let (l, w) = (r.length, r.outer_width());
    let mut out = vec![
        cuboid(Part::Channel, true, [at, 0.0, 0.0], [l, w, r.base], None),
        cuboid(
            Part::Channel,
            false,
            [at, 0.0, r.base],
            [l, r.wall, r.inner_height],
            Some("join"),
        ),
        cuboid(
            Part::Channel,
            false,
            [at, w - r.wall, r.base],
            [l, r.wall, r.inner_height],
            Some("join"),
        ),
    ];
    for x in centres(l, r.exit_pitch, r.exit_width) {
        out.push(cuboid(
            Part::Channel,
            false,
            [at + x - r.exit_width / 2.0, -OVERRUN, r.base],
            [r.exit_width, w + 2.0 * OVERRUN, r.inner_height + OVERRUN],
            Some("cut"),
        ));
    }
    for x in centres(l, r.hole_pitch, r.hole_diameter) {
        out.push(Step {
            command: "solid.cylinder",
            params: json!({
                "base": [round(at + x), round(w / 2.0), -OVERRUN],
                "diameter": r.hole_diameter,
                "height": round(r.base + 2.0 * OVERRUN),
                "operation": "cut",
            }),
            part: Part::Channel,
            creates: false,
        });
    }
    if r.lid {
        let y0 = w + SPACING;
        let lip = r.wall;
        let z = r.lid_thickness;
        out.push(cuboid(Part::Lid, true, [at, y0, 0.0], [l, w, z], None));
        out.push(cuboid(
            Part::Lid,
            false,
            [at, y0 + r.wall + r.fit, z],
            [l, lip, r.lip_height],
            Some("join"),
        ));
        out.push(cuboid(
            Part::Lid,
            false,
            [at, y0 + w - r.wall - r.fit - lip, z],
            [l, lip, r.lip_height],
            Some("join"),
        ));
    }
    out
}

pub fn notes(r: &Request, bed: f64) -> Vec<String> {
    let mut notes = Vec::new();
    if r.length > bed {
        notes.push(tf(
            "Longer than your bed ({0} mm): split it with Split for printer.",
            &[&decimal(bed, 0)],
        ));
    }
    if r.lid {
        notes.push(t(
            "The lid is a press fit: print a short piece first and adjust Fit if it is too tight or too loose.",
        ));
    }
    notes
}

pub fn reply(r: &Request, channel: &str, lid: Option<&str>, bed: f64) -> Value {
    json!({
        "channel": channel,
        "lid": lid,
        "outer_width": round(r.outer_width()),
        "outer_height": round(r.outer_height()),
        "exits": centres(r.length, r.exit_pitch, r.exit_width).len(),
        "holes": centres(r.length, r.hole_pitch, r.hole_diameter).len(),
        "notes": notes(r, bed),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn requests() {
        let r = request(&json!({})).expect("request");
        assert_eq!(
            (r.length, r.inner_width, r.inner_height, r.wall, r.base),
            (100.0, 15.0, 12.0, 1.6, 2.0)
        );
        assert!(r.lid);
        assert_eq!((r.exit_pitch, r.hole_pitch, r.fit), (0.0, 0.0, 0.1));
        for p in [
            json!({"lid": "yes"}),
            json!({"length": 5}),
            json!({"inner_width": 4}),
            json!({"lip_height": 12}),
            json!({"hole_pitch": 50, "hole_diameter": 14}),
            json!({"exit_pitch": 8}),
        ] {
            assert!(request(&p).is_err(), "{p}");
        }
        // without a lid the lips do not matter
        assert!(request(&json!({"lid": false, "inner_width": 4})).is_ok());
    }

    #[test]
    fn centres_are_centred() {
        assert_eq!(centres(100.0, 25.0, 6.0), vec![12.5, 37.5, 62.5, 87.5]);
        assert_eq!(centres(100.0, 0.0, 6.0), Vec::<f64>::new());
        assert_eq!(centres(5.0, 10.0, 6.0), Vec::<f64>::new());
        assert_eq!(centres(10.0, 50.0, 6.0), vec![5.0]);
    }

    fn volume(steps: &[Step], part: Part) -> f64 {
        steps
            .iter()
            .filter(|s| s.part == part)
            .map(|s| {
                let p = &s.params;
                let v = if s.command == "solid.box" {
                    p["length"].as_f64().unwrap_or(0.0)
                        * p["width"].as_f64().unwrap_or(0.0)
                        * p["height"].as_f64().unwrap_or(0.0)
                } else {
                    0.0
                };
                if p["operation"] == "cut" { -v } else { v }
            })
            .sum()
    }

    #[test]
    fn builds_channel_and_lid() {
        let r = request(&json!({})).expect("request");
        let s = steps(&r, 0.0);
        assert_eq!(s.len(), 6);
        assert!(s[0].creates && s[3].creates && s[3].part == Part::Lid);
        // channel: 100 · 18.2 · 2 + 2 · 100 · 1.6 · 12; lid 100 · 18.2 · 1.6 + 2 · 100 · 1.6 · 3
        assert!((volume(&s, Part::Channel) - (3640.0 + 3840.0)).abs() < 1e-9);
        assert!((volume(&s, Part::Lid) - (2912.0 + 960.0)).abs() < 1e-9);
        // lips 0.1 inside the walls: walls' inner faces at 1.6 and 16.6, lid 28.2 further on
        assert_eq!(s[4].params["corner"], json!([0.0, 29.9, 1.6]));
        assert_eq!(s[5].params["corner"], json!([0.0, 43.1, 1.6]));
    }

    #[test]
    fn exits_and_holes() {
        let r =
            request(&json!({"exit_pitch": 25, "hole_pitch": 50, "lid": false})).expect("request");
        let s = steps(&r, 10.0);
        assert_eq!(s.len(), 3 + 4 + 2);
        // exit slots cut the walls: 4 · 6 · 2 · 1.6 · 12 (the cut tool reaches past)
        let slot = &s[3].params;
        assert_eq!(slot["corner"], json!([19.5, -1.0, 2.0]));
        assert_eq!(slot["operation"], "cut");
        let hole = &s[7].params;
        assert_eq!(hole["base"], json!([35.0, 9.1, -1.0]));
        let removed = 4.0 * 6.0 * 2.0 * 1.6 * 12.0 + 2.0 * PI * 1.7 * 1.7 * 2.0;
        assert!(removed > 0.0);
        let rep = reply(&r, CHANNEL, None, 220.0);
        assert_eq!(
            (rep["exits"].as_u64(), rep["holes"].as_u64()),
            (Some(4), Some(2))
        );
        assert!(rep["notes"].as_array().is_some_and(Vec::is_empty));
        assert_eq!(notes(&r, 80.0).len(), 1);
    }
}
