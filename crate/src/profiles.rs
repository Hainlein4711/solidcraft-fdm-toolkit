//! Named printer profiles: the printer and filament, the saved clearance and the saved insert
//! hole dimensions under one name, one of them active. Pure and testable without the host.
//!
//! User storage key `profiles`:
//! `{"active": "Mk4 PLA", "profiles": {"Mk4 PLA": {"printer": {"bed_x": 250, …},
//! "clearance": 0.2, "sizes": {"M3": {"hole_diameter": 4.1, …}, "M4": null}}}}`.
//!
//! Versions before 0.28.0 kept one printer (`printer`), clearances per name (`tolerances`) and one
//! list of insert dimensions (`sizes`). Until the first save of a profile they are read as
//! profiles: one per named clearance, each with that printer, else a single `default`. The old
//! keys are never written again, so going back to an older version finds its settings.
//!
//! `sizes` stays the shared starting point of every profile: a profile's own entry for a size
//! wins, and `null` there means the table value (the size was reset in this profile).

use serde_json::{Map, Value, json};

use crate::heat_set::{self, PlanError, field};
use crate::i18n::{self, t, tf};
use crate::insert_test;
use crate::preflight::Profile;
use crate::tolerance;

pub const DEFAULT_NAME: &str = "default";
const MAX_NAME: usize = 40;
/// Keeps the plugin's settings well below SolidCraft's 64 KiB per plugin.
const MAX_PROFILES: usize = 30;

/// Every profile, and the active one's name. There is always an active profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Store {
    active: String,
    profiles: Map<String, Value>,
    /// The insert dimensions saved before 0.28.0.
    shared_sizes: Map<String, Value>,
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= MAX_NAME
        && !name.chars().any(char::is_control)
}

fn new_profile(printer: &Value) -> Value {
    json!({ "printer": Profile::from_stored(printer).to_json() })
}

/// A profile name parameter, trimmed; `None` when missing or empty.
fn name_param(params: &Value, key: &'static str) -> Result<Option<String>, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => {
            let s = s.trim();
            if s.chars().count() > MAX_NAME {
                Err(field(key, tf("at most {0} characters", &[&MAX_NAME])))
            } else if !valid_name(s) {
                Err(field(key, "must be printable text"))
            } else {
                Ok(Some(s.to_string()))
            }
        }
        Some(_) => Err(field(key, "must be text")),
    }
}

impl Store {
    /// Reads the stored values (`null` when a key is absent): `stored` from 0.28.0 on, else the
    /// older `printer` and `tolerances`; `sizes` in both cases.
    pub fn load(stored: &Value, printer: &Value, tolerances: &Value, sizes: &Value) -> Store {
        let shared_sizes = sizes.as_object().cloned().unwrap_or_default();
        let mut profiles: Map<String, Value> = Map::new();
        if let Some(all) = stored.get("profiles").and_then(Value::as_object) {
            for (name, p) in all {
                if valid_name(name) && p.is_object() {
                    profiles.insert(name.clone(), p.clone());
                }
            }
        }
        let mut active = stored.get("active").and_then(Value::as_str);
        if profiles.is_empty() {
            for (name, clearance) in tolerance::profiles(tolerances) {
                if valid_name(&name) {
                    let mut p = new_profile(printer);
                    p["clearance"] = clearance;
                    profiles.insert(name, p);
                }
            }
            active = tolerances.get("active").and_then(Value::as_str);
        }
        let active = match active.filter(|a| profiles.contains_key(*a)) {
            Some(a) => a.to_string(),
            // A profile the user never made active must not start to apply by itself.
            None => {
                let mut name = DEFAULT_NAME.to_string();
                let mut n = 2;
                while profiles.contains_key(&name) {
                    name = format!("{DEFAULT_NAME} {n}");
                    n += 1;
                }
                profiles.insert(name.clone(), new_profile(printer));
                name
            }
        };
        Store {
            active,
            profiles,
            shared_sizes,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "active": self.active, "profiles": self.profiles })
    }

    pub fn active(&self) -> &str {
        &self.active
    }

    fn names(&self) -> Vec<&String> {
        self.profiles.keys().collect()
    }

    fn printer_of(&self, name: &str) -> Profile {
        let stored = self.profiles.get(name).and_then(|p| p.get("printer"));
        Profile::from_stored(stored.unwrap_or(&Value::Null))
    }

    /// The active profile's printer and filament.
    pub fn printer(&self) -> Profile {
        self.printer_of(&self.active)
    }

    /// The saved clearances in the shape `tolerance` reads: the profiles that have one, and the
    /// active profile's name.
    pub fn clearances(&self) -> Value {
        let all: Map<String, Value> = self
            .profiles
            .iter()
            .filter_map(|(name, p)| Some((name.clone(), p.get("clearance")?.clone())))
            .collect();
        json!({ "active": self.active, "profiles": all })
    }

    /// The insert dimensions that apply in the active profile, per size.
    pub fn sizes(&self) -> Value {
        self.sizes_of(&self.active)
    }

    fn sizes_of(&self, name: &str) -> Value {
        let mut all = self.shared_sizes.clone();
        let own = self.profiles.get(name).and_then(|p| p.get("sizes"));
        for (size, dims) in own.and_then(Value::as_object).into_iter().flatten() {
            if dims.is_null() {
                all.remove(size);
            } else {
                all.insert(size.clone(), dims.clone());
            }
        }
        Value::Object(all)
    }

    /// Makes `sizes` the insert dimensions of the active profile; other profiles keep theirs.
    /// `sizes` is `Store::sizes` after a change.
    pub fn set_sizes(&mut self, sizes: &Value) {
        self.set_sizes_of(&self.active.clone(), sizes);
    }

    fn set_sizes_of(&mut self, name: &str, sizes: &Value) {
        let empty = Map::new();
        let wanted = sizes.as_object().unwrap_or(&empty);
        let mut own = Map::new();
        for (size, dims) in wanted {
            if self.shared_sizes.get(size) != Some(dims) {
                own.insert(size.clone(), dims.clone());
            }
        }
        for size in self.shared_sizes.keys() {
            if !wanted.contains_key(size) {
                own.insert(size.clone(), Value::Null);
            }
        }
        if let Some(p) = self
            .profiles
            .get_mut(name)
            .and_then(Value::as_object_mut)
        {
            if own.is_empty() {
                p.remove("sizes");
            } else {
                p.insert("sizes".into(), Value::Object(own));
            }
        }
    }

    fn has_room(&self, key: &'static str) -> Result<(), PlanError> {
        if self.profiles.len() < MAX_PROFILES {
            Ok(())
        } else {
            Err(field(
                key,
                tf(
                    "at most {0} profiles: delete one first",
                    &[&MAX_PROFILES],
                ),
            ))
        }
    }

    /// `tolerance-save`: puts the clearance into the named profile (the active one when none is
    /// named). A new name makes a profile with the active profile's printer. Returns the reply.
    pub fn save_clearance(&mut self, params: &Value) -> Result<Value, PlanError> {
        let saved = tolerance::save_request(params)?;
        let name = self.named_or_new(params)?;
        self.profiles[&name]["clearance"] = json!(saved.clearance);
        if saved.make_active {
            self.active = name.clone();
        }
        Ok(json!({
            "saved": { "profile": name, "clearance": saved.clearance },
            "active": self.active,
            "profiles": self.clearances()["profiles"],
        }))
    }

    /// `tolerance-save` for an insert: puts the hole into the named profile, like
    /// `save_clearance`. `last` is the last insert test plate.
    pub fn save_insert(&mut self, params: &Value, last: &Value) -> Result<Value, PlanError> {
        let make_active = tolerance::make_active(params)?;
        let name = self.named_or_new(params)?;
        let mut sizes = self.sizes_of(&name);
        let (size, dims) = insert_test::save_request(params, last, &sizes)?;
        sizes[&size] = dims.clone();
        self.set_sizes_of(&name, &sizes);
        if make_active {
            self.active = name.clone();
        }
        Ok(json!({
            "saved": { "profile": name, "size": size, "dimensions": dims },
            "active": self.active,
        }))
    }

    /// The profile a `tolerance-save` call names, else the active one. A new name makes a
    /// profile with the active profile's printer.
    fn named_or_new(&mut self, params: &Value) -> Result<String, PlanError> {
        let name = name_param(params, "profile")?.unwrap_or_else(|| self.active.clone());
        if !self.profiles.contains_key(&name) {
            self.has_room("profile")?;
            let printer = self.printer().to_json();
            self.profiles.insert(name.clone(), new_profile(&printer));
        }
        Ok(name)
    }

    /// The profile a `printer-profile` call is about: the one named, else the active one.
    fn chosen(&self, params: &Value) -> Result<String, PlanError> {
        let name = name_param(params, "profile")?.unwrap_or_else(|| self.active.clone());
        if self.profiles.contains_key(&name) {
            Ok(name)
        } else {
            Err(field(
                "profile",
                tf(
                    "no profile named `{0}`: enter a new name in the field below",
                    &[&name],
                ),
            ))
        }
    }

    /// `printer-profile`: saves the chosen profile's printer and makes it active, under a new name
    /// when one is given, or deletes it. Fields left out keep the chosen profile's values.
    pub fn edit(&mut self, params: &Value) -> Result<Value, PlanError> {
        if !params.is_object() {
            return Err(field("params", "must be an object"));
        }
        let chosen = self.chosen(params)?;
        match params.get("action") {
            None | Some(Value::Null) => self.save_printer(params, chosen),
            Some(Value::String(s)) if s == "save" => self.save_printer(params, chosen),
            Some(Value::String(s)) if s == "delete" => self.delete(&chosen),
            Some(Value::String(s)) if s == "reset-holes" => self.reset_holes(params, &chosen),
            // `language` belongs to no profile: lib.rs handles it.
            Some(_) => Err(field(
                "action",
                "must be `save`, `delete`, `reset-holes` or `language`",
            )),
        }
    }

    fn save_printer(&mut self, params: &Value, chosen: String) -> Result<Value, PlanError> {
        let stored = self.printer_of(&chosen).to_json();
        let printer = Profile::with_params(&stored, params)?.to_json();
        let name = match name_param(params, "new_name")? {
            Some(new) => {
                if self.profiles.contains_key(&new) {
                    return Err(field(
                        "new_name",
                        tf("`{0}` exists already: choose it as the profile", &[&new]),
                    ));
                }
                self.has_room("new_name")?;
                // Clearance and insert holes are measured per printer and material: a new
                // profile starts without them.
                self.profiles.insert(new.clone(), new_profile(&printer));
                new
            }
            None => {
                self.profiles[&chosen]["printer"] = printer.clone();
                chosen
            }
        };
        self.active = name.clone();
        Ok(json!({ "profile": name, "printer": printer, "profiles": self.names() }))
    }

    /// Forgets the profile's insert dimensions for one size or all. The active profile stays.
    fn reset_holes(&mut self, params: &Value, name: &str) -> Result<Value, PlanError> {
        let (left, mut reply) = heat_set::reset(params, &self.sizes_of(name))?;
        self.set_sizes_of(name, &left);
        reply["profile"] = json!(name);
        Ok(reply)
    }

    fn delete(&mut self, name: &str) -> Result<Value, PlanError> {
        if self.profiles.len() < 2 {
            return Err(field("profile", "the only profile cannot be deleted"));
        }
        self.profiles.remove(name);
        if self.active == name
            && let Some(first) = self.profiles.keys().next()
        {
            self.active = first.clone();
        }
        Ok(json!({
            "deleted": name,
            "profile": self.active,
            "printer": self.printer().to_json(),
            "profiles": self.names(),
        }))
    }

    /// Dialog patches for `printer-profile`: the profiles to choose from and the chosen one's
    /// values.
    pub fn edit_patches(&self, values: &Value) -> Value {
        let chosen = values
            .get("profile")
            .and_then(Value::as_str)
            .filter(|n| self.profiles.contains_key(*n))
            .unwrap_or(&self.active);
        let choices: Vec<Value> = self
            .names()
            .into_iter()
            .map(|n| {
                let title = if *n == self.active {
                    tf("{0} (active)", &[n])
                } else {
                    n.clone()
                };
                json!({ "const": n, "title": title })
            })
            .collect();
        let clearance = self.profiles[chosen]
            .get("clearance")
            .and_then(Value::as_f64);
        let hint = match clearance {
            Some(c) => tf("Saved clearance: {0} mm.", &[&c]),
            None => t("No clearance saved for this profile yet."),
        };
        // Hidden fields get no patch.
        let mut patches = match values.get("action").and_then(Value::as_str) {
            None | Some("save") => self.printer_of(chosen).dialog_patches(),
            Some("language") => return json!({ "language": { "default": i18n::current().code() } }),
            Some(_) => json!({}),
        };
        patches["profile"] = json!({ "choices": choices, "default": self.active, "hint": hint });
        patches
    }

    /// Dialog patches for `tolerance-save`: the active profile's name, the clearance of the
    /// profile typed, and the names there are.
    pub fn clearance_patches(&self, values: &Value) -> Value {
        let typed = values
            .get("profile")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let name = typed.unwrap_or(&self.active);
        let list = self
            .names()
            .into_iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        let list: String = list.chars().take(200).collect();
        let mut profile = json!({ "hint": tf("Your profiles: {0}. A new name makes a new profile.", &[&list]) });
        if typed.is_none() {
            profile["default"] = json!(self.active);
        }
        let mut patches = json!({ "profile": profile });
        let insert = values.get("save").and_then(Value::as_str) == Some("insert");
        if let Some(c) = tolerance::profiles(&self.clearances()).get(name)
            && !insert
        {
            patches["clearance"] = json!({ "default": c });
        }
        patches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Value = Value::Null;

    fn legacy() -> Store {
        Store::load(
            &NONE,
            &json!({"bed_x": 256, "density": 1.27}),
            &json!({"active": "PETG", "profiles": {"PETG": 0.3, "PLA": 0.2, "bad": 9}}),
            &json!({"M3": {"hole_diameter": 4.2}, "M4": {"hole_diameter": 5.7}}),
        )
    }

    fn reload(s: &Store) -> Store {
        Store::load(
            &s.to_json(),
            &json!({"bed_x": 11}),
            &json!({"active": "old", "profiles": {"old": 1}}),
            &Value::Object(s.shared_sizes.clone()),
        )
    }

    #[test]
    fn a_new_user_has_one_default_profile() {
        let s = Store::load(&NONE, &NONE, &NONE, &NONE);
        assert_eq!(s.active(), "default");
        assert_eq!(s.printer(), crate::preflight::DEFAULT_PROFILE);
        assert_eq!(tolerance::active_clearance(&s.clearances()), None);
        assert_eq!(s.sizes(), json!({}));
    }

    #[test]
    fn older_settings_become_profiles() {
        let s = legacy();
        assert_eq!(s.active(), "PETG");
        assert_eq!(s.names(), ["PETG", "PLA"]);
        assert_eq!(s.printer_of("PLA").bed_x, 256.0);
        assert_eq!(s.printer().density, 1.27);
        assert_eq!(tolerance::active_clearance(&s.clearances()), Some(0.3));
        assert_eq!(s.sizes()["M3"]["hole_diameter"], 4.2);
        // Only a printer saved: one profile with it.
        let s = Store::load(&NONE, &json!({"bed_x": 256}), &NONE, &NONE);
        assert_eq!((s.active(), s.printer().bed_x), ("default", 256.0));
        // A clearance that never was active stays inactive.
        let s = Store::load(
            &NONE,
            &NONE,
            &json!({"profiles": {"default": 0.3}}),
            &NONE,
        );
        assert_eq!(s.active(), "default 2");
        assert_eq!(tolerance::active_clearance(&s.clearances()), None);
    }

    #[test]
    fn saved_profiles_win_over_older_settings() {
        let s = legacy();
        assert_eq!(reload(&s), s);
    }

    #[test]
    fn broken_storage_never_panics() {
        for v in [
            json!([]),
            json!("x"),
            json!({"active": 3, "profiles": []}),
            json!({"active": "a", "profiles": {"a": 1, "": {}, "b\n": {}}}),
            json!({"active": "a", "profiles": {"a": {"printer": 1, "clearance": "x", "sizes": 2}}}),
        ] {
            let mut s = Store::load(&v, &v, &NONE, &v);
            assert_eq!(s.printer(), crate::preflight::DEFAULT_PROFILE);
            assert_eq!(tolerance::active_clearance(&s.clearances()), None);
            let _ = s.sizes();
            let _ = s.edit_patches(&v);
            let _ = s.clearance_patches(&v);
            s.set_sizes(&json!({"M3": {"hole_diameter": 4.1}}));
            assert_eq!(s.sizes()["M3"]["hole_diameter"], 4.1);
        }
    }

    #[test]
    fn add_switch_and_delete() {
        let mut s = legacy();
        let r = s
            .edit(&json!({"new_name": " Mini ", "bed_x": 180}))
            .expect("new");
        assert_eq!(r["profile"], "Mini");
        assert_eq!(r["profiles"], json!(["Mini", "PETG", "PLA"]));
        // The new profile starts from the chosen one's printer, without its clearance.
        assert_eq!((s.printer().bed_x, s.printer().density), (180.0, 1.27));
        assert_eq!(tolerance::active_clearance(&s.clearances()), None);
        s.edit(&json!({"profile": "PLA"})).expect("switch");
        assert_eq!((s.active(), s.printer().bed_x), ("PLA", 256.0));
        assert_eq!(tolerance::active_clearance(&s.clearances()), Some(0.2));
        let r = s
            .edit(&json!({"profile": "PLA", "action": "delete"}))
            .expect("delete");
        assert_eq!((&r["deleted"], &r["profile"]), (&json!("PLA"), &json!("Mini")));
        s.edit(&json!({"profile": "PETG", "action": "delete"}))
            .expect("delete");
        assert_eq!(s.active(), "Mini");
        assert!(s.edit(&json!({"action": "delete"})).is_err());
    }

    #[test]
    fn edit_refuses_bad_input() {
        let mut s = legacy();
        let before = s.clone();
        for p in [
            json!(null),
            json!({"profile": "missing"}),
            json!({"profile": 3}),
            json!({"new_name": "PLA"}),
            json!({"new_name": "a\nb"}),
            json!({"new_name": "x".repeat(41)}),
            json!({"action": "rename"}),
            json!({"bed_x": 5}),
        ] {
            assert!(s.edit(&p).is_err(), "{p}");
        }
        assert_eq!(s, before);
        for i in s.profiles.len()..MAX_PROFILES {
            s.edit(&json!({"new_name": format!("p{i}")})).expect("room");
        }
        assert!(s.edit(&json!({"new_name": "one more"})).is_err());
        assert!(
            s.save_clearance(&json!({"profile": "one more", "clearance": 0.2}))
                .is_err()
        );
    }

    #[test]
    fn reset_holes_of_one_profile() {
        let mut s = legacy();
        for name in ["PLA", "PETG"] {
            s.edit(&json!({"profile": name})).expect("switch");
            s.set_sizes(&json!({"M3": {"hole_diameter": 4.1}, "M4": {"hole_diameter": 5.5}}));
        }
        let r = s
            .edit(&json!({"action": "reset-holes", "profile": "PLA", "size": "M3"}))
            .expect("reset");
        assert_eq!(r, json!({"reset": ["M3"], "profile": "PLA"}));
        assert_eq!(s.active(), "PETG");
        assert_eq!(s.sizes_of("PLA"), json!({"M4": {"hole_diameter": 5.5}}));
        assert_eq!(s.sizes()["M3"]["hole_diameter"], 4.1);
        let r = s.edit(&json!({"action": "reset-holes"})).expect("all");
        assert_eq!(r, json!({"reset": ["M3", "M4"], "profile": "PETG"}));
        assert!(s.edit(&json!({"action": "reset-holes", "size": "M99"})).is_err());
    }

    #[test]
    fn clearance_goes_into_a_profile() {
        let mut s = legacy();
        let r = s
            .save_clearance(&json!({"profile": " ABS ", "clearance": 0.4, "make_active": false}))
            .expect("save");
        assert_eq!(r["saved"], json!({"profile": "ABS", "clearance": 0.4}));
        assert_eq!(r["active"], "PETG");
        assert_eq!(s.printer_of("ABS").bed_x, 256.0);
        s.save_clearance(&json!({"clearance": 0.25})).expect("save");
        assert_eq!(tolerance::active_clearance(&s.clearances()), Some(0.25));
        s.save_clearance(&json!({"profile": "ABS", "clearance": 0.45}))
            .expect("save");
        assert_eq!(s.active(), "ABS");
        assert!(s.save_clearance(&json!({"profile": "ABS"})).is_err());
    }

    #[test]
    fn insert_holes_belong_to_the_active_profile() {
        let mut s = legacy();
        let mut sizes = s.sizes();
        sizes["M3"] = json!({"hole_diameter": 4.1});
        sizes["M5"] = json!({"hole_diameter": 6.5});
        s.set_sizes(&sizes);
        assert_eq!(s.sizes(), sizes);
        s.edit(&json!({"profile": "PLA"})).expect("switch");
        assert_eq!(s.sizes()["M3"]["hole_diameter"], 4.2);
        assert_eq!(s.sizes().get("M5"), None);
        // A reset here gives the table value here only.
        s.set_sizes(&json!({"M4": {"hole_diameter": 5.7}}));
        let mut s = reload(&s);
        assert_eq!(s.sizes(), json!({"M4": {"hole_diameter": 5.7}}));
        s.edit(&json!({"profile": "PETG"})).expect("switch");
        assert_eq!(s.sizes(), sizes);
    }

    #[test]
    fn an_insert_hole_goes_into_the_named_profile() {
        let mut s = legacy();
        let last = json!({"size": "M3", "insert_length": 5.7, "diameters": [3.9, 4.0, 4.1]});
        let r = s
            .save_insert(&json!({"profile": "PLA", "hole": "3", "make_active": false}), &last)
            .expect("save");
        assert_eq!(r["saved"]["size"], "M3");
        assert_eq!(r["active"], "PETG");
        assert_eq!(s.sizes()["M3"]["hole_diameter"], 4.2);
        s.save_insert(&json!({"profile": "ABS", "hole": "1"}), &last)
            .expect("save");
        assert_eq!(s.active(), "ABS");
        assert_eq!(s.sizes()["M3"]["hole_diameter"], 3.9);
        s.edit(&json!({"profile": "PLA"})).expect("switch");
        assert_eq!(s.sizes()["M3"]["hole_diameter"], 4.1);
        assert_eq!(s.sizes()["M4"]["hole_diameter"], 5.7);
        assert!(s.save_insert(&json!({"hole": "9"}), &last).is_err());
    }

    #[test]
    fn dialogs_show_the_chosen_profile() {
        let mut s = legacy();
        s.edit(&json!({"new_name": "Mini", "bed_x": 180})).expect("new");
        let p = s.edit_patches(&json!({}));
        assert_eq!(p["profile"]["default"], "Mini");
        assert_eq!(
            p["profile"]["choices"],
            json!([{"const": "Mini", "title": "Mini (active)"}, {"const": "PETG", "title": "PETG"}, {"const": "PLA", "title": "PLA"}])
        );
        assert_eq!(p["bed_x"]["default"], 180.0);
        let p = s.edit_patches(&json!({"profile": "PLA", "action": "save"}));
        assert_eq!(p["bed_x"]["default"], 256.0);
        assert_eq!(p["profile"]["hint"], "Saved clearance: 0.2 mm.");
        // Hidden fields get no patch.
        let p = s.edit_patches(&json!({"profile": "PLA", "action": "delete"}));
        assert_eq!(p.get("bed_x"), None);
        let p = s.edit_patches(&json!({"action": "reset-holes"}));
        assert_eq!((p.get("bed_x"), p.get("profile").is_some()), (None, true));
        let p = s.edit_patches(&json!({"action": "language"}));
        assert_eq!(p, json!({"language": {"default": "en"}}));
        let p = s.clearance_patches(&json!({}));
        assert_eq!(p["profile"]["default"], "Mini");
        assert_eq!(p.get("clearance"), None);
        let p = s.clearance_patches(&json!({"profile": "PLA"}));
        assert_eq!(p["clearance"]["default"], 0.2);
        assert_eq!(p["profile"].get("default"), None);
    }
}
