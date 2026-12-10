//! Arrange on the plate: set bodies down on Z = 0 and lay them out side by side within the
//! printer's bed, `spacing` apart. Pure and testable without the host.
//!
//! Bodies are laid out by their bounding boxes as they stand (turn them first with Print
//! orientation's "Rotate body"), in rows along X starting at the bed's corner (0, 0), the
//! deepest first. A body that does not fit on the remaining bed starts the next plate, laid out
//! the same way 20 mm to the right of the previous one, so a slicer can take one plate at a
//! time. A body bigger than the bed gets a plate of its own and is named in the reply.

use serde_json::{Value, json};

use crate::heat_set::{PlanError, field};
use crate::i18n::tf;
use crate::split::Bbox;

const SPACING: (f64, f64) = (0.0, 50.0);
/// The gap between plates, in mm.
const PLATE_GAP: f64 = 20.0;
/// Moves shorter than this are left out, in mm.
const STILL: f64 = 1e-6;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub bodies: Vec<String>,
    pub spacing: f64,
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    if !params.is_object() {
        return Err(field("params", "must be an object"));
    }
    let bodies = crate::split::bodies(params)?;
    let spacing = match params.get("spacing") {
        None | Some(Value::Null) => 5.0,
        Some(v) => {
            let n = v
                .as_f64()
                .ok_or_else(|| field("spacing", "must be a number"))?;
            if !(n.is_finite() && n >= SPACING.0 && n <= SPACING.1) {
                return Err(field(
                    "spacing",
                    tf("must be between {0} and {1}", &[&SPACING.0, &SPACING.1]),
                ));
            }
            n
        }
    };
    Ok(Request { bodies, spacing })
}

/// Where one body goes: its new bounding box corner and the move there.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub body: String,
    pub plate: usize,
    pub corner: [f64; 3],
    pub translate: [f64; 3],
    pub too_big: bool,
}

fn round(x: f64) -> f64 {
    let r = (x * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

/// Lays the bodies out. `boxes` are the bodies' bounding boxes in the order picked.
pub fn layout(boxes: &[(String, Bbox)], bed: (f64, f64), spacing: f64) -> Vec<Place> {
    let size = |b: &Bbox| (b.max[0] - b.min[0], b.max[1] - b.min[1]);
    let mut order: Vec<&(String, Bbox)> = boxes.iter().collect();
    // deepest first, then widest, so each row's depth is set by its first body
    order.sort_by(|a, b| {
        let (wa, da) = size(&a.1);
        let (wb, db) = size(&b.1);
        db.total_cmp(&da).then(wb.total_cmp(&wa))
    });
    let mut out = Vec::with_capacity(order.len());
    let (mut plate, mut x, mut y, mut row_depth, mut plate_width) =
        (0usize, 0.0, 0.0, 0.0f64, 0.0f64);
    let mut offset = 0.0;
    let mut used = false;
    for (name, b) in order {
        let (w, d) = size(b);
        let too_big = w > bed.0 || d > bed.1;
        let new_plate = |plate: &mut usize, offset: &mut f64, plate_width: &mut f64| {
            *offset += plate_width.max(bed.0) + PLATE_GAP;
            *plate += 1;
            *plate_width = 0.0;
        };
        if used && (too_big || x + w > bed.0) {
            // next row
            x = 0.0;
            y += row_depth + spacing;
            row_depth = 0.0;
        }
        if used && (too_big || y + d > bed.1) {
            new_plate(&mut plate, &mut offset, &mut plate_width);
            x = 0.0;
            y = 0.0;
            row_depth = 0.0;
        }
        let corner = [offset + x, y, 0.0];
        let translate = [
            round(corner[0] - b.min[0]),
            round(corner[1] - b.min[1]),
            round(-b.min[2]),
        ];
        out.push(Place {
            body: name.clone(),
            plate,
            corner: corner.map(round),
            translate,
            too_big,
        });
        used = true;
        plate_width = plate_width.max(x + w);
        row_depth = row_depth.max(d);
        x += w + spacing;
        if too_big {
            // nothing else shares its plate
            new_plate(&mut plate, &mut offset, &mut plate_width);
            x = 0.0;
            y = 0.0;
            row_depth = 0.0;
            used = false;
        }
    }
    out
}

/// The `solid.move` call for one place; `None` when the body is already there.
pub fn move_call(p: &Place) -> Option<Value> {
    if p.translate.iter().all(|t| t.abs() < STILL) {
        return None;
    }
    Some(json!({
        "bodies": [p.body],
        "translate": p.translate,
        "name": "Arrange on plate",
    }))
}

pub fn reply(places: &[Place]) -> Value {
    let plates = places.iter().map(|p| p.plate + 1).max().unwrap_or(0);
    let too_big: Vec<&str> = places
        .iter()
        .filter(|p| p.too_big)
        .map(|p| p.body.as_str())
        .collect();
    let note = (!too_big.is_empty()).then(|| {
        tf(
            "bigger than the bed: {0}. Split them with Split for printer.",
            &[&too_big.join(", ")],
        )
    });
    json!({
        "plates": plates,
        "bodies": places.iter().map(|p| json!({
            "body": p.body,
            "plate": p.plate + 1,
            "corner": p.corner,
        })).collect::<Vec<_>>(),
        "note": note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(name: &str, min: [f64; 3], size: [f64; 3]) -> (String, Bbox) {
        (
            name.into(),
            Bbox {
                min,
                max: [min[0] + size[0], min[1] + size[1], min[2] + size[2]],
            },
        )
    }

    #[test]
    fn rows_then_plates() {
        let boxes = vec![
            bx("A", [0.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
            bx("B", [10.2, 0.0, 0.0], [10.0, 10.0, 10.0]),
            bx("C", [50.0, 50.0, 5.0], [80.0, 30.0, 4.0]),
            bx("D", [-20.0, 0.0, -3.0], [60.0, 30.0, 2.0]),
        ];
        let p = layout(&boxes, (100.0, 50.0), 5.0);
        let get = |n: &str| p.iter().find(|q| q.body == n).cloned().expect("placed");
        // deepest first, wider first: C, D, A, B. D does not fit beside C (80 + 5 + 60 > 100)
        // nor in a second row (35 + 30 > 50): it starts plate 2 at 100 + 20; A and B follow it.
        assert_eq!(get("C").corner, [0.0, 0.0, 0.0]);
        assert_eq!(get("C").translate, [-50.0, -50.0, -5.0]);
        assert_eq!((get("D").plate, get("D").corner), (1, [120.0, 0.0, 0.0]));
        assert_eq!(get("D").translate, [140.0, 0.0, 3.0]);
        assert_eq!((get("A").plate, get("A").corner), (1, [185.0, 0.0, 0.0]));
        assert_eq!((get("B").plate, get("B").corner), (1, [200.0, 0.0, 0.0]));
        assert_eq!(reply(&p)["plates"], json!(2));
        assert_eq!(reply(&p)["note"], Value::Null);
    }

    #[test]
    fn too_big_gets_its_own_plate() {
        let boxes = vec![
            bx("Big", [0.0, 0.0, 0.0], [300.0, 40.0, 10.0]),
            bx("S", [0.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
        ];
        let p = layout(&boxes, (220.0, 220.0), 5.0);
        assert!(p[0].too_big && p[0].plate == 0);
        assert_eq!(
            (p[1].body.as_str(), p[1].plate, p[1].corner),
            ("S", 1, [320.0, 0.0, 0.0])
        );
        assert_eq!(
            reply(&p)["note"],
            json!("bigger than the bed: Big. Split them with Split for printer.")
        );
    }

    #[test]
    fn calls_and_requests() {
        let still = Place {
            body: "A".into(),
            plate: 0,
            corner: [0.0; 3],
            translate: [0.0; 3],
            too_big: false,
        };
        assert_eq!(move_call(&still), None);
        let moved = Place {
            translate: [1.0, 0.0, 0.0],
            ..still
        };
        assert_eq!(
            move_call(&moved).map(|c| c["translate"].clone()),
            Some(json!([1.0, 0.0, 0.0]))
        );
        assert_eq!(
            request(&json!({"bodies": ["A"]})).map(|r| r.spacing),
            Ok(5.0)
        );
        assert!(request(&json!({"bodies": ["A"], "spacing": 60})).is_err());
        assert!(request(&json!({})).is_err());
    }
}
