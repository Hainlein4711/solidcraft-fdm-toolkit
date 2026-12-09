//! FDM-Werkzeugkasten für SolidCraft: Konstruktionshilfen für den FDM-3D-Druck.
//!
//! Einträge:
//! - `heat-set-hole`: Aufnahmebohrung für Gewindeeinsätze aus Messing (Heat-Set), mit
//!   Vorbelegung aus eigenen, gespeicherten Maßen (Dialog-Hook) und Speichern als Standard.
//! - `reset-sizes`: löscht gespeicherte eigene Maße wieder.

mod heat_set;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-dialog-plugin" });

    use craft::plugin::types::{FieldFailure, PluginError};
    use craft::plugin::{commands, user_storage};
    use exports::craft::plugin::dialog_provider;
    use exports::craft::plugin::entry::Guest;
    use serde_json::Value;

    use crate::heat_set::{self, PlanError};

    /// Schlüssel der eigenen Maße im Benutzerspeicher.
    const STORAGE_KEY: &str = "sizes";

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params: Value =
                serde_json::from_str(&params).map_err(|e| invalid("params", e.to_string()))?;
            match entry.as_str() {
                "heat-set-hole" => heat_set_hole(&params),
                "reset-sizes" => reset_sizes(&params),
                _ => Err(invalid("entry", format!("unbekannter Eintrag `{entry}`"))),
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

    /// Die gespeicherten eigenen Maße; ohne Eintrag ein leeres Objekt.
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
