//! FDM Toolkit for SolidCraft: design helpers for FDM 3D printing.
//!
//! Entries:
//! - `heat-set-hole`: holes for brass heat-set threaded inserts, prefilled from the user's
//!   own saved dimensions (dialog hook), with saving as default.
//! - `reset-sizes`: deletes the user's saved dimensions again.
//! - `orient-for-print`: finds the flat face to print a body on with the least overhang and sets
//!   it as the body's print face (a long job with progress).

mod heat_set;
mod orient;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-dialog-plugin" });

    use craft::plugin::log::Level;
    use craft::plugin::types::{FieldFailure, PluginError};
    use craft::plugin::{commands, control, log, user_storage};
    use exports::craft::plugin::dialog_provider;
    use exports::craft::plugin::entry::Guest;
    use serde_json::{Value, json};

    use crate::heat_set::{self, PlanError};
    use crate::orient;

    /// Key of the user's own dimensions in user storage.
    const STORAGE_KEY: &str = "sizes";

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params: Value =
                serde_json::from_str(&params).map_err(|e| invalid("params", e.to_string()))?;
            match entry.as_str() {
                "heat-set-hole" => heat_set_hole(&params),
                "reset-sizes" => reset_sizes(&params),
                "orient-for-print" => orient_for_print(&params),
                _ => Err(invalid("entry", format!("unknown entry `{entry}`"))),
            }
        }
    }

    impl dialog_provider::Guest for Plugin {
        fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
            if entry != "heat-set-hole" {
                return Ok("{}".into());
            }
            let values: Value =
                serde_json::from_str(&values).map_err(|e| invalid("values", e.to_string()))?;
            Ok(heat_set::dialog_patches(&values, &stored()?).to_string())
        }
    }

    /// The saved dimensions; an empty object when nothing is stored.
    fn stored() -> Result<Value, PluginError> {
        Ok(user_storage::get(STORAGE_KEY)?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| Value::Object(Default::default())))
    }

    fn heat_set_hole(params: &Value) -> Result<String, PluginError> {
        let plan = heat_set::plan(params, &stored()?).map_err(from_plan)?;
        for call in &plan.calls {
            commands::run("solid.hole", &call.to_string())?;
        }
        if let Some(save) = &plan.save {
            user_storage::set(STORAGE_KEY, &save.to_string())?;
        }
        Ok(plan.reply.to_string())
    }

    fn reset_sizes(params: &Value) -> Result<String, PluginError> {
        let (left, reply) = heat_set::reset(params, &stored()?).map_err(from_plan)?;
        if left.as_object().is_some_and(|m| m.is_empty()) {
            user_storage::remove(STORAGE_KEY)?;
        } else {
            user_storage::set(STORAGE_KEY, &left.to_string())?;
        }
        Ok(reply.to_string())
    }

    fn orient_for_print(params: &Value) -> Result<String, PluginError> {
        let request = orient::request(params).map_err(from_plan)?;
        let mut replies = Vec::with_capacity(request.bodies.len());
        let total = request.bodies.len() as f32;
        for (i, body) in request.bodies.iter().enumerate() {
            let faces: Value = parse(&commands::run(
                "model.faces",
                &json!({ "body": body }).to_string(),
            )?)?;
            let candidates = orient::candidates(&faces, request.candidates);
            let mut evaluations = Vec::with_capacity(candidates.len());
            for (k, candidate) in candidates.iter().enumerate() {
                if control::cancelled() {
                    return Err(PluginError::Cancelled);
                }
                control::progress(
                    (i as f32 + k as f32 / candidates.len().max(1) as f32) / total,
                    &format!("{body}: face {} of {}", k + 1, candidates.len()),
                );
                let up = candidate.up();
                let down = [-up[0], -up[1], -up[2]];
                let along = parse(&commands::run(
                    "inspect.overhang.report",
                    &orient::report_call(body, up, request.angle).to_string(),
                )?)?;
                let against = parse(&commands::run(
                    "inspect.overhang.report",
                    &orient::report_call(body, down, request.angle).to_string(),
                )?)?;
                if let Some(e) = orient::evaluate(candidate, &along, &against) {
                    evaluations.push(e);
                }
            }
            orient::rank(&mut evaluations);
            let mut rotated = false;
            let mut applied = false;
            if let Some(best) = evaluations.first() {
                let mut face = best.clone();
                if request.rotate {
                    if let Some(call) = orient::move_call(body, best) {
                        commands::run("solid.move", &call.to_string())?;
                        rotated = true;
                    }
                    face.candidate.point = orient::moved_point(best);
                }
                if request.apply {
                    commands::run(
                        "body.print_face",
                        &orient::print_face_call(body, &face).to_string(),
                    )?;
                    applied = true;
                }
            }
            log::log(
                Level::Info,
                &orient::summary(body, &evaluations, applied, rotated),
            );
            replies.push(orient::body_reply(body, &evaluations, applied, rotated));
        }
        control::progress(1.0, "done");
        Ok(json!({ "bodies": replies }).to_string())
    }

    fn parse(text: &str) -> Result<Value, PluginError> {
        serde_json::from_str(text).map_err(|e| invalid("reply", e.to_string()))
    }

    fn from_plan(e: PlanError) -> PluginError {
        match e {
            PlanError::Field { field, reason } => invalid(field, reason),
        }
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: reason.into(),
        })
    }

    export!(Plugin);
}
