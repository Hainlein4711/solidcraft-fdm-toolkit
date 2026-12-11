//! Hose barb: a barbed hose connector (straight coupler or reducer) with an optional hex grip,
//! made as a new body beside the design. Pure and testable without the host.
//!
//! The part stands on Z = 0 along +Z, as it prints: upright, without supports. The larger end
//! goes down. Each end is a shaft at the hose's inside diameter with `barbs` ramps that grow by
//! `grip` on each side; the ramps widen away from the tip, so the hose slides on and holds.
//!
//! - Lower end: the ramps widen upwards, at most 45° from vertical (the ramp is at least as long
//!   as the grip), and their sharp back steps face up. Nothing overhangs.
//! - Upper end: the ramps narrow upwards; a sharp back step would face down, so it is a 45° cone
//!   instead.
//! - Middle: a hex grip whose underside is chamfered at 45°, down to a hexagon that lies inside
//!   the lower shaft, so no flat underside is left; or without hex a 45° cone from the lower to the
//!   upper shaft. The hex is made and chamfered as a body of its own, then joined.
//! - A bore runs through, `wall` thinner than the smaller shaft.
//!
//! Built from cylinders, cones and one extruded hexagon, so the volume is exact.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::t;

const DIAMETER: (f64, f64) = (2.0, 60.0);
const BARBS: (f64, f64) = (1.0, 6.0);
const WALL: (f64, f64) = (0.8, 10.0);
const GRIP: (f64, f64) = (0.0, 5.0);
const HEX: (f64, f64) = (0.0, 100.0);
const HEX_HEIGHT: (f64, f64) = (2.0, 50.0);
const COLLAR: (f64, f64) = (0.0, 50.0);
/// How far the corners of the chamfer's small bottom hexagon stay inside the lower shaft, mm.
const INSIDE: f64 = 0.3;
/// The bore's cut reaches this far past both ends, mm.
const OVERRUN: f64 = 1.0;

pub const BODY: &str = "Hose barb";
pub const HEX_BODY: &str = "Hose barb hex";

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// The lower (larger) end's hose inside diameter.
    pub lower: f64,
    /// The upper end's hose inside diameter.
    pub upper: f64,
    /// Whether the ends were swapped so the larger one is at the bottom.
    pub swapped: bool,
    pub barbs: usize,
    pub wall: f64,
    /// The radial grip per end; given or automatic.
    pub grip_lower: f64,
    pub grip_upper: f64,
    pub hex: bool,
    pub hex_size: f64,
    pub hex_height: f64,
    pub collar: f64,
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

/// The automatic grip for a hose of inside diameter `d`: a tenth of it, at least 0.5 mm,
/// rounded to 0.05 mm.
pub fn auto_grip(d: f64) -> f64 {
    round(((d * 0.1).max(0.5) * 20.0).round() / 20.0)
}

/// The automatic hex size across flats: the largest barb plus 4 mm, rounded up to whole mm.
pub fn auto_hex(r: &Request) -> f64 {
    let barb = (r.lower + 2.0 * r.grip_lower).max(r.upper + 2.0 * r.grip_upper);
    (barb + 4.0).ceil()
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let hex = match params.get("hex") {
        None | Some(Value::Null) => true,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field("hex", "must be true or false"))?,
    };
    let barbs = number(params, "barbs", 3.0, BARBS)?;
    if barbs.fract() != 0.0 {
        return Err(field("barbs", "must be a whole number"));
    }
    let first = number(params, "hose_diameter", 8.0, DIAMETER)?;
    let second = match number(params, "second_diameter", 0.0, (0.0, DIAMETER.1))? {
        0.0 => first,
        d if d < DIAMETER.0 => {
            return Err(field(
                "second_diameter",
                "must be 0 (same as the first end) or at least 2",
            ));
        }
        d => d,
    };
    let grip = number(params, "grip", 0.0, GRIP)?;
    let (lower, upper, swapped) = if second > first {
        (second, first, true)
    } else {
        (first, second, false)
    };
    let pick = |d: f64| if grip > 0.0 { grip } else { auto_grip(d) };
    let mut r = Request {
        lower,
        upper,
        swapped,
        barbs: barbs as usize,
        wall: number(params, "wall", 1.2, WALL)?,
        grip_lower: pick(lower),
        grip_upper: pick(upper),
        hex,
        hex_size: number(params, "hex_size", 0.0, HEX)?,
        hex_height: number(params, "hex_height", 6.0, HEX_HEIGHT)?,
        collar: number(params, "collar", 3.0, COLLAR)?,
    };
    if r.bore() < 1.0 {
        return Err(field(
            "wall",
            "leaves no bore: the smaller hose diameter must be at least two walls plus 1 mm",
        ));
    }
    if r.hex {
        let auto = auto_hex(&r);
        if r.hex_size == 0.0 {
            r.hex_size = auto;
        } else if r.hex_size < auto - 2.0 {
            return Err(field(
                "hex_size",
                crate::i18n::tf(
                    "must be at least {0} mm: 2 mm wider than the largest barb",
                    &[&crate::i18n::decimal(auto - 2.0, 2)],
                ),
            ));
        }
        if r.hex_chamfer() > r.hex_height - 0.5 {
            return Err(field(
                "hex_height",
                crate::i18n::tf(
                    "too low for the hex's 45° underside: at least {0} mm",
                    &[&crate::i18n::decimal(r.hex_chamfer() + 0.5, 2)],
                ),
            ));
        }
    }
    Ok(r)
}

impl Request {
    pub fn bore(&self) -> f64 {
        round(self.upper - 2.0 * self.wall)
    }

    /// Length of one ramp: at least the grip (so at most 45°), three grips, or half the diameter.
    pub fn ramp(d: f64, grip: f64) -> f64 {
        round((3.0 * grip).max(0.5 * d))
    }

    /// The width (and height) of the 45° chamfer under the hex: down to a hexagon whose corners
    /// lie [`INSIDE`] within the lower shaft.
    pub fn hex_chamfer(&self) -> f64 {
        let corner = self.lower / 2.0 - INSIDE;
        round(self.hex_size / 2.0 - corner * 3f64.sqrt() / 2.0)
    }

    pub fn lower_length(&self) -> f64 {
        round(self.barbs as f64 * Self::ramp(self.lower, self.grip_lower) + self.collar)
    }

    /// Height of the middle: the hex, or the 45° cone between the shafts.
    pub fn middle_height(&self) -> f64 {
        if self.hex {
            self.hex_height
        } else {
            round((self.lower - self.upper) / 2.0)
        }
    }

    pub fn upper_length(&self) -> f64 {
        let ramp = Self::ramp(self.upper, self.grip_upper);
        round(self.collar + self.barbs as f64 * (self.grip_upper + ramp))
    }

    pub fn height(&self) -> f64 {
        round(self.lower_length() + self.middle_height() + self.upper_length())
    }

    /// The radius the part reaches from its axis, for placing it.
    pub fn reach(&self) -> f64 {
        if self.hex {
            // the hexagon's corners
            self.hex_size / 3f64.sqrt()
        } else {
            (self.lower / 2.0 + self.grip_lower).max(self.upper / 2.0 + self.grip_upper)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Barb,
    Hex,
}

/// One host command on `part`. `creates`: the command that makes the part's body. The lib names
/// the bodies: `targets` of the other solid commands (the part's body), `body` of the chamfer
/// (the hex), and `target` and `tools` of the combine (the hex joined to the barb). A `sketch` of
/// `null` is filled with the sketch the last `sketch.create` made.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub command: &'static str,
    pub params: Value,
    pub part: Part,
    pub creates: bool,
}

fn step(command: &'static str, params: Value) -> Step {
    Step {
        command,
        params,
        part: Part::Barb,
        creates: false,
    }
}

fn hex_step(command: &'static str, params: Value) -> Step {
    Step {
        part: Part::Hex,
        ..step(command, params)
    }
}

fn cylinder(c: [f64; 2], z: f64, d: f64, h: f64, op: &str) -> Step {
    step(
        "solid.cylinder",
        json!({
            "base": [round(c[0]), round(c[1]), round(z)],
            "diameter": round(d),
            "height": round(h),
            "operation": op,
        }),
    )
}

fn cone(c: [f64; 2], z: f64, d: f64, top: f64, h: f64) -> Step {
    step(
        "solid.cone",
        json!({
            "base": [round(c[0]), round(c[1]), round(z)],
            "diameter": round(d),
            "top_diameter": round(top),
            "height": round(h),
            "operation": "join",
        }),
    )
}

/// Angles of the hexagon's edge midpoints, degrees (Circumscribed Polygon with angle 90°).
const FLATS: [f64; 6] = [30.0, 90.0, 150.0, 210.0, 270.0, 330.0];

/// The host commands, the part's axis at X = `at` + its reach, Y = its reach.
pub fn steps(r: &Request, at: f64) -> Vec<Step> {
    let reach = r.reach();
    let c = [at + reach, reach];
    let (dl, du, gl, gu) = (r.lower, r.upper, r.grip_lower, r.grip_upper);
    let n = r.barbs;
    let mut out = Vec::new();
    // lower end, tip at Z = 0
    let lower = r.lower_length();
    let mid = r.middle_height();
    // with a hex the lower shaft runs on through it, so the chamfered hex sits on a full shaft
    let shaft = if r.hex { lower + mid } else { lower };
    let mut first = cylinder(c, 0.0, dl, shaft, "new");
    first.params["body_name"] = json!(BODY);
    if let Some(o) = first.params.as_object_mut() {
        o.remove("operation");
    }
    first.creates = true;
    out.push(first);
    let ramp_l = Request::ramp(dl, gl);
    for k in 0..n {
        out.push(cone(c, k as f64 * ramp_l, dl, dl + 2.0 * gl, ramp_l));
    }
    // middle
    if r.hex {
        out.push(step(
            "sketch.create",
            json!({
                "plane": {
                    "origin": [round(c[0]), round(c[1]), round(lower)],
                    "x_dir": [1.0, 0.0, 0.0],
                    "y_dir": [0.0, 1.0, 0.0],
                },
                "name": "Hose barb hex",
            }),
        ));
        out.push(step(
            "sketch.polygon.circumscribed",
            json!({
                "center": [0.0, 0.0],
                "diameter": round(r.hex_size),
                "sides": 6,
                "angle": 90,
            }),
        ));
        out.push(step("sketch.finish", json!({})));
        out.push(Step {
            creates: true,
            ..hex_step(
                "solid.extrude",
                json!({
                    "sketch": null,
                    "distance": round(mid),
                    "operation": "new",
                    "body_name": HEX_BODY,
                }),
            )
        });
        let apothem = r.hex_size / 2.0;
        let edges: Vec<Value> = FLATS
            .iter()
            .map(|a| {
                let a = a.to_radians();
                json!([
                    round(c[0] + apothem * a.cos()),
                    round(c[1] + apothem * a.sin()),
                    round(lower)
                ])
            })
            .collect();
        out.push(hex_step(
            "solid.chamfer",
            json!({
                "edges": edges,
                "distance": r.hex_chamfer(),
                "tangent_chain": false,
            }),
        ));
        out.push(step("solid.combine", json!({ "operation": "join" })));
    } else if mid > 0.0 {
        // narrowing upwards: a 45° cone, nothing overhangs
        out.push(cone(c, lower, dl, du, mid));
    }
    // upper end, from the middle up to the tip
    let z0 = round(lower + mid);
    let upper = r.upper_length();
    out.push(cylinder(c, z0, du, upper, "join"));
    let ramp_u = Request::ramp(du, gu);
    for k in 0..n {
        let z = z0 + r.collar + k as f64 * (gu + ramp_u);
        // 45° back cone, then the ramp narrowing to the shaft
        out.push(cone(c, z, du, du + 2.0 * gu, gu));
        out.push(cone(c, z + gu, du + 2.0 * gu, du, ramp_u));
    }
    // the bore
    out.push(cylinder(
        c,
        -OVERRUN,
        r.bore(),
        r.height() + 2.0 * OVERRUN,
        "cut",
    ));
    out
}

pub fn notes(r: &Request) -> Vec<String> {
    let mut notes = vec![t(
        "Print upright as built, the larger end down: no supports needed.",
    )];
    notes.push(t(
        "Set enough walls in your slicer that the barbs print solid, without infill; otherwise it can leak.",
    ));
    if r.swapped {
        notes.push(t(
            "The ends were swapped so the larger one is at the bottom.",
        ));
    }
    notes
}

pub fn reply(r: &Request, body: &str) -> Value {
    json!({
        "body": body,
        "lower_end": round(r.lower),
        "upper_end": round(r.upper),
        "barb_diameter_lower": round(r.lower + 2.0 * r.grip_lower),
        "barb_diameter_upper": round(r.upper + 2.0 * r.grip_upper),
        "bore": r.bore(),
        "hex": if r.hex { json!(round(r.hex_size)) } else { Value::Null },
        "height": r.height(),
        "notes": notes(r),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        let r = request(&json!({})).expect("request");
        assert_eq!((r.lower, r.upper, r.barbs, r.wall), (8.0, 8.0, 3, 1.2));
        assert_eq!((r.grip_lower, r.grip_upper), (0.8, 0.8));
        assert!(r.hex && !r.swapped);
        // largest barb 9.6 + 4 → 14
        assert_eq!(r.hex_size, 14.0);
        assert_eq!(r.bore(), 5.6);
        for p in [
            json!({"hex": "yes"}),
            json!({"barbs": 2.5}),
            json!({"barbs": 0}),
            json!({"hose_diameter": 1}),
            json!({"second_diameter": 1}),
            json!({"hose_diameter": 4, "wall": 1.6}),
            json!({"hex_size": 9}),
            json!({"hex_size": 40, "hex_height": 6}),
        ] {
            assert!(request(&p).is_err(), "{p}");
        }
        assert!(request(&json!({"hex": false, "hex_size": 9})).is_ok());
        let s = request(&json!({"hose_diameter": 6, "second_diameter": 10})).expect("request");
        assert_eq!((s.lower, s.upper, s.swapped), (10.0, 6.0, true));
        assert_eq!((s.grip_lower, s.grip_upper), (1.0, 0.6));
        assert_eq!(auto_grip(3.0), 0.5);
        assert_eq!(auto_grip(12.3), 1.25);
    }

    #[test]
    fn ramps_are_printable() {
        for d in [2.0, 4.0, 8.0, 20.0, 60.0] {
            for g in [0.5, auto_grip(d), 5.0] {
                // at most 45° from vertical
                assert!(Request::ramp(d, g) >= g, "{d} {g}");
            }
        }
    }

    #[test]
    fn builds_coupler_with_hex() {
        let r = request(&json!({})).expect("request");
        let s = steps(&r, 0.0);
        // cylinder, 3 cones, hex (4), chamfer, combine, upper cylinder, 6 cones, bore
        assert_eq!(s.len(), 1 + 3 + 6 + 1 + 6 + 1);
        let made: Vec<(usize, Part)> = s
            .iter()
            .enumerate()
            .filter(|(_, x)| x.creates)
            .map(|(i, x)| (i, x.part))
            .collect();
        assert_eq!(made, vec![(0, Part::Barb), (7, Part::Hex)]);
        assert_eq!(s[7].params["body_name"], HEX_BODY);
        assert_eq!(s[0].params["body_name"], BODY);
        assert!(s[0].params.get("operation").is_none());
        // ramp 4 (half the diameter), collar 3: lower end 15; upper 3 + 3 · (0.8 + 4)
        assert_eq!(r.lower_length(), 15.0);
        assert_eq!(r.upper_length(), 17.4);
        assert_eq!(r.height(), 38.4);
        let reach = 14.0 / 3f64.sqrt();
        assert_eq!(
            s[0].params["base"],
            json!([round(reach), round(reach), 0.0])
        );
        assert_eq!(s[1].params["top_diameter"], 9.6);
        assert_eq!((s[8].command, s[8].part), ("solid.chamfer", Part::Hex));
        // down to a hexagon with corners 3.7 from the axis: 7 − 3.7 · √3/2
        assert_eq!(
            s[8].params["distance"],
            round(7.0 - 3.7 * 3f64.sqrt() / 2.0)
        );
        assert_eq!((s[9].command, s[9].part), ("solid.combine", Part::Barb));
        let last = &s[s.len() - 1].params;
        assert_eq!(last["operation"], "cut");
        assert_eq!(last["height"], 40.4);
        // the upper end's first barb: back cone then ramp
        assert_eq!(s[11].params["base"][2], 24.0);
        assert_eq!(s[11].params["height"], 0.8);
        assert_eq!(s[12].params["base"][2], 24.8);
        assert_eq!(s[12].params["top_diameter"], 8.0);
    }

    #[test]
    fn builds_reducer_without_hex() {
        let r =
            request(&json!({"hose_diameter": 6, "second_diameter": 10, "hex": false, "barbs": 2}))
                .expect("request");
        let s = steps(&r, 5.0);
        // cylinder, 2 cones, middle cone, upper cylinder, 4 cones, bore
        assert_eq!(s.len(), 1 + 2 + 1 + 1 + 4 + 1);
        let mid = &s[3].params;
        assert_eq!(
            (mid["diameter"].as_f64(), mid["top_diameter"].as_f64()),
            (Some(10.0), Some(6.0))
        );
        assert_eq!(mid["height"], 2.0);
        assert_eq!(r.bore(), 3.6);
        let rep = reply(&r, BODY);
        assert_eq!(rep["hex"], Value::Null);
        assert_eq!(rep["notes"].as_array().map(Vec::len), Some(3));
        // equal ends without hex: no middle at all
        let same = request(&json!({"hex": false})).expect("request");
        assert_eq!(steps(&same, 0.0).len(), 1 + 3 + 1 + 6 + 1);
    }
}
