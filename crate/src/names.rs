//! Free names for the sketches and named cylinders a tool creates.
//!
//! SolidCraft refuses a sketch whose name another feature already has ("another feature is
//! called …"), and a refused command ends the whole run, so a tool with a fixed sketch name
//! failed on its second use in a design. A cylinder may share its name, but a pattern then
//! cannot tell which feature it copies (the knurl's groove). [`run`] sends both with the wanted
//! name, or the first free "name (2)", "name (3)", … and passes every other command on unchanged.

use std::collections::HashSet;

use serde_json::Value;

#[derive(Debug, Default)]
pub struct FeatureNames {
    taken: HashSet<String>,
}

impl FeatureNames {
    /// The names of the design's features, from a `document.inspect` reply. A reply without a
    /// timeline gives an empty set; the host still refuses a clash then.
    pub fn from_document(doc: &Value) -> Self {
        let taken = doc
            .get("timeline")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.get("name")?.as_str().map(str::to_string))
            .collect();
        FeatureNames { taken }
    }

    /// `wanted` if no feature has it yet, else the first free `wanted (n)`; it is then taken.
    pub fn claim(&mut self, wanted: &str) -> String {
        let mut name = wanted.to_string();
        let mut n = 2_u32;
        while self.taken.contains(&name) {
            name = format!("{wanted} ({n})");
            n = n.saturating_add(1);
        }
        self.taken.insert(name.clone());
        name
    }
}

#[cfg(target_arch = "wasm32")]
pub use host::{run, start};

#[cfg(target_arch = "wasm32")]
mod host {
    use std::cell::RefCell;

    use serde_json::{Value, json};

    use super::FeatureNames;
    use crate::component::craft::plugin::commands;
    use crate::component::craft::plugin::types::{FieldFailure, PluginError};

    thread_local! {
        /// The feature names of this run's design, read when the run first needs a name.
        static NAMES: RefCell<Option<FeatureNames>> = const { RefCell::new(None) };
    }

    /// Forgets the last run's design. Call it at the start of every run.
    pub fn start() {
        NAMES.set(None);
    }

    /// Runs a command; `sketch.create` and `solid.cylinder` get a name no other feature has.
    pub fn run(command: &str, params: &str) -> Result<String, PluginError> {
        if !matches!(command, "sketch.create" | "solid.cylinder") {
            return commands::run(command, params);
        }
        let mut call = parse(params)?;
        let Some(wanted) = call.get("name").and_then(Value::as_str).map(str::to_string) else {
            return commands::run(command, params);
        };
        if NAMES.with_borrow(Option::is_none) {
            // Names only: nothing is measured, so a large design stays quick.
            let query = json!({"timeline": "summary", "bodies": false, "sketches": false});
            let doc = parse(&commands::run("document.inspect", &query.to_string())?)?;
            NAMES.set(Some(FeatureNames::from_document(&doc)));
        }
        let name = NAMES.with_borrow_mut(|names| names.as_mut().map(|n| n.claim(&wanted)));
        if let Some(name) = name {
            call["name"] = json!(name);
        }
        commands::run(command, &call.to_string())
    }

    fn parse(text: &str) -> Result<Value, PluginError> {
        serde_json::from_str(text).map_err(|e| {
            PluginError::InvalidInput(FieldFailure {
                field: "reply".into(),
                reason: e.to_string(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_taken_name_gets_the_first_free_number() {
        let doc = json!({"timeline": [{"name": "Box1"}, {"name": "Slot"}, {"name": "Slot (2)"}]});
        let mut names = FeatureNames::from_document(&doc);
        assert_eq!(names.claim("Label"), "Label");
        assert_eq!(names.claim("Slot"), "Slot (3)");
    }

    #[test]
    fn names_claimed_in_one_run_do_not_clash() {
        let mut names = FeatureNames::from_document(&json!({}));
        assert_eq!(names.claim("Slot"), "Slot");
        assert_eq!(names.claim("Slot"), "Slot (2)");
        assert_eq!(names.claim("Slot"), "Slot (3)");
    }

    #[test]
    fn hostile_replies_give_an_empty_set() {
        for doc in [
            json!(null),
            json!({"timeline": "x"}),
            json!({"timeline": [1, null, {"name": 5}, {"id": 3}]}),
        ] {
            assert_eq!(FeatureNames::from_document(&doc).claim("Slot"), "Slot");
        }
    }
}
