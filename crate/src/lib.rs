//! FDM-Werkzeugkasten für SolidCraft: Konstruktionshilfen für den FDM-3D-Druck.
//!
//! Erster Eintrag: `heat-set-hole`, eine Aufnahmebohrung für Gewindeeinsätze aus Messing,
//! die mit dem Lötkolben eingeschmolzen werden.

mod heat_set;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

    use craft::plugin::commands;
    use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
    use exports::craft::plugin::entry::Guest;

    use crate::heat_set::{self, PlanError};

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            match entry.as_str() {
                "heat-set-hole" => heat_set_hole(&params),
                _ => Err(invalid("entry", format!("unbekannter Eintrag `{entry}`"))),
            }
        }
    }

    fn heat_set_hole(params: &str) -> Result<String, PluginError> {
        let params: serde_json::Value = serde_json::from_str(params).map_err(|e| invalid("params", e.to_string()))?;
        let plan = heat_set::plan(&params).map_err(|e| match e {
            PlanError::Field { field, reason } => invalid(field, reason),
        })?;
        for call in &plan.calls {
            commands::run("solid.hole", &call.to_string()).map_err(|e| match e {
                PluginError::CommandFailed(f) => PluginError::CommandFailed(CommandFailure { command: f.command, reason: f.reason }),
                other => other,
            })?;
        }
        Ok(plan.reply.to_string())
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.into() })
    }

    export!(Plugin);
}
