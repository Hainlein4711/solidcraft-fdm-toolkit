//! FDM Toolkit for SolidCraft: design helpers for FDM 3D printing.
//!
//! Entries:
//! - `heat-set-hole`: holes for brass heat-set threaded inserts, prefilled from the user's
//!   own saved dimensions (dialog hook), with saving as default; `mount: boss` puts each into a
//!   new standoff boss (see `boss`).
//! - `nut-pocket`: captive nut pockets; `insertion: side` cuts a slot from the side instead.
//! - `orient-for-print`: finds the flat face to print a body on with the least overhang and sets
//!   it as the body's print face (a long job with progress).
//! - `preflight`: the Preflight panel, a per-body check of build volume, overhang and filament,
//!   marked outdated when the design changes (`preflight-changed`); its Refresh button runs
//!   `preflight` again, Check gaps runs `preflight-gaps`.
//! - `preflight-fix`: the panel's Fix selected button, the suggested fix for the picked body
//!   (split, best orientation or chamfered rounds, see `preflight::suggested_fix`).
//! - `printer-profile`: named printer profiles (printer, filament, saved clearance and insert holes):
//!   edit, add, switch, delete, reset the saved insert holes (see `profiles`). The active one
//!   applies in every other tool. Its `language` action sets the language of the plugin's messages
//!   (English or German), see `i18n`.
//! - `tolerance-test`, `tolerance-save`, `apply-clearance`: a printable clearance test piece,
//!   the measured clearance per printer and material, and applying it to mating faces.
//! - `printable-edges`: turns rounded edges that face down into 45° chamfers, or with
//!   `edges: first-layer` chamfers the edges of the face each body is printed on against the
//!   squashed first layer (elephant foot).
//! - `pip-hinge`: a print-in-place hinge, or with `type: living` a living hinge (see `flex`).
//! - `split-for-printer`: cuts bodies too big for the printer into pieces with dowel holes (a long
//!   job with progress).
//! - `lightweight-pattern`: a grid of cells cut into a flat face to save material, laid out for
//!   FDM (see `pattern`).
//! - `snap-fit`: a snap arm on one part and the matching window in the other (see `snap`).
//! - `flexure`: a printed meander spring or parallel-blade guide (see `flexure`).
//! - `cable-channel`: a cable channel with a press-on lid, exits and screw holes (see `cable`).
//! - `fit-pocket`: cuts a part out of a holder with the saved clearance (see `pocket`).
//! - `hose-barb`: a barbed hose coupler or reducer with a hex grip, printable upright (see `hose`).

mod arrange;
mod boss;
mod bottom;
mod cable;
mod counterbore;
mod flex;
mod flexure;
mod heat_set;
mod hinge;
mod hose;
mod host;
mod i18n;
mod insert_test;
mod knurl;
mod label;
mod names;
mod notes;
mod nut;
mod orient;
mod pattern;
mod pocket;
mod preflight;
mod profiles;
mod rounds;
mod snap;
mod split;
mod teardrop;
mod tolerance;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "panel-dialog-plugin" });

    use craft::plugin::log::Level;
    use craft::plugin::types::{FieldFailure, PluginError, Value as Cell};
    use craft::plugin::ui;
    use craft::plugin::{control, design_state, forms, log, storage, user_storage};
    use exports::craft::plugin::dialog_provider;
    use exports::craft::plugin::entry::Guest;
    use exports::craft::plugin::ui_provider;
    use serde_json::{Value, json};

    use crate::arrange;
    use crate::boss;
    use crate::bottom;
    use crate::cable;
    use crate::counterbore;
    use crate::flex;
    use crate::flexure;
    use crate::heat_set::{self, PlanError};
    use crate::hinge;
    use crate::hose;
    use crate::host;
    use crate::i18n::{self, Lang, t, tf};
    use crate::insert_test;
    use crate::knurl;
    use crate::label;
    use crate::notes;
    use crate::nut;
    use crate::orient;
    use crate::pattern;
    use crate::pocket;
    use crate::preflight::{self, Profile};
    use crate::profiles::Store;
    use crate::rounds;
    use crate::snap;
    use crate::split;
    use crate::teardrop;
    use crate::tolerance;

    /// Key of the printer profiles in user storage.
    const PROFILES_KEY: &str = "profiles";
    /// Keys used before 0.28.0, only read since (see `profiles`): the user's own insert
    /// dimensions, the printer and the saved clearances.
    const SIZES_KEY: &str = "sizes";
    const PRINTER_KEY: &str = "printer";
    const TOLERANCE_KEY: &str = "tolerances";
    /// Key of the last insert test plate, in user storage.
    const INSERT_TEST_KEY: &str = "insert-test";
    /// Key of the plugin's language in user storage.
    const LANGUAGE_KEY: &str = "language";
    /// Key of the design token a Preflight fix measured last, in user storage.
    const FIXED_KEY: &str = "preflight-fixed";
    const PANEL: &str = "preflight";

    /// The host's commands, with a free name for every new named body.
    mod commands {
        use std::cell::RefCell;

        use super::craft::plugin::commands;
        use super::{PluginError, Value, json};
        use crate::host;
        use crate::names;

        thread_local! {
            /// This run's last `inspect.measure` reply: the names the design has.
            static MEASURED: RefCell<Option<String>> = const { RefCell::new(None) };
        }

        /// Forgets the last run's design.
        pub fn start() {
            MEASURED.set(None);
            names::start();
        }

        pub fn run(command: &str, args: &str) -> Result<String, PluginError> {
            if command == "inspect.measure" {
                let reply = commands::run(command, args)?;
                MEASURED.set(Some(reply.clone()));
                return Ok(reply);
            }
            if !args.contains("\"body_name\"") {
                return names::run(command, args);
            }
            let mut call: Value = super::parse(args)?;
            if MEASURED.with_borrow(Option::is_none) {
                run("inspect.measure", "{}")?;
            }
            if let Some(wanted) = call["body_name"].as_str() {
                let name = MEASURED.with_borrow(|reply| {
                    host::free_name(wanted, reply.as_deref().unwrap_or_default())
                });
                call["body_name"] = json!(name);
            }
            commands::run(command, &call.to_string())
        }
    }

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            use_stored_language();
            commands::start();
            let params: Value =
                serde_json::from_str(&params).map_err(|e| invalid("params", e.to_string()))?;
            let result = match entry.as_str() {
                "heat-set-hole" => {
                    if host::second(&params, "mount", ["face", "boss"]).map_err(from_plan)? {
                        insert_boss(&params)
                    } else {
                        heat_set_hole(&params)
                    }
                }
                "nut-pocket" => {
                    if host::second(&params, "insertion", ["face", "side"]).map_err(from_plan)? {
                        nut_slot(&params)
                    } else {
                        nut_pocket(&params)
                    }
                }
                "orient-for-print" => orient_for_print(&params),
                "preflight" => {
                    let reply = refresh(false)?;
                    ui::show_panel(PANEL, true)?;
                    Ok(reply)
                }
                // SolidCraft counts `inspect.clearance` as a changing command, which a read entry
                // may not call: the gap check is its own (edit) entry and button.
                "preflight-gaps" => refresh(true),
                "preflight-changed" => {
                    // Picking a row in the table names this entry too (it keeps the listener out
                    // of the Plugins menu): a pick changes nothing, so the numbers stay.
                    if preflight::is_ui_event(&params) {
                        return Ok("{}".into());
                    }
                    // Runs on every design change with a small budget: measuring here could run
                    // out of the listener's fuel. It only sets the check line: "up to date" for
                    // the design a fix just measured, else outdated. The rows stay as they are
                    // (a listener may not call `clear-data`).
                    let up_to_date = preflight::same_design(
                        user_storage::get(FIXED_KEY)?.as_deref(),
                        &design_state::get_token()?,
                    );
                    let line = if up_to_date {
                        preflight::fresh_data()
                    } else {
                        preflight::stale_data()
                    };
                    ui::set_data(PANEL, &to_data(line))?;
                    Ok(json!({ "up_to_date": up_to_date }).to_string())
                }
                "preflight-fix" => preflight_fix(&params),
                "printer-profile" => printer_profile(&params),
                "print-notes" => print_notes(&params),
                "printable-edges" => {
                    if host::second(&params, "edges", ["rounds", "first-layer"])
                        .map_err(from_plan)?
                    {
                        elephant_foot(&params)
                    } else {
                        printable_edges(&params)
                    }
                }
                "pip-hinge" => {
                    if host::second(&params, "type", ["print-in-place", "living"])
                        .map_err(from_plan)?
                    {
                        living_hinge(&params)
                    } else {
                        fit_view(pip_hinge(&params))
                    }
                }
                "part-label" => part_label(&params),
                "knurl" => knurl_face(&params),
                "arrange" => arrange_on_plate(&params),
                "lightweight-pattern" => lightweight_pattern(&params),
                "snap-fit" => snap_fit(&params),
                "flexure" => fit_view(flexure_part(&params)),
                "cable-channel" => fit_view(cable_channel(&params)),
                "hose-barb" => fit_view(hose_barb(&params)),
                "fit-pocket" => fit_pocket(&params),
                "tolerance-test" => fit_view(tolerance_test(&params)),
                "split-for-printer" => split_for_printer(&params),
                "teardrop-hole" => teardrop_hole(&params),
                "counterbore-bridge" => counterbore_bridge(&params),
                "tolerance-save" => {
                    let mut store = store()?;
                    let reply = if insert_test::wanted(&params, "save").map_err(from_plan)? {
                        store.save_insert(&params, &stored_value(INSERT_TEST_KEY)?)
                    } else {
                        store.save_clearance(&params)
                    }
                    .map_err(from_plan)?;
                    save_store(&store)?;
                    Ok(reply.to_string())
                }
                "apply-clearance" => {
                    let (calls, reply) =
                        tolerance::apply(&params, &stored_tolerances()?).map_err(from_plan)?;
                    for call in &calls {
                        commands::run("solid.offset_face", &call.to_string())?;
                    }
                    Ok(reply.to_string())
                }
                "edit-last" => run_edit_last(),
                _ => Err(invalid("entry", tf("unknown entry `{0}`", &[&entry]))),
            };
            if result.is_ok()
                && !is_preview()
                && !matches!(
                    entry.as_str(),
                    "edit-last"
                        | "preflight"
                        | "preflight-gaps"
                        | "preflight-fix"
                        | "preflight-changed"
                        | "printer-profile"
                        | "tolerance-save"
                        | "print-notes"
                )
            {
                let saved = json!({ "entry": entry, "params": params });
                let _ = storage::put_blob(
                    "last_run.json",
                    saved.to_string().as_bytes(),
                    false,
                    false,
                );
            }
            result.map_err(|e| name_field(&entry, e))
        }
    }

    fn run_edit_last() -> Result<String, PluginError> {
        let Ok(bytes) = storage::get_blob(None, "last_run.json", 0, 1_048_576) else {
            return Err(invalid(
                "edit-last",
                "no previous FDM Toolkit feature found in this design yet: run a feature tool first",
            ));
        };
        if bytes.is_empty() {
            return Err(invalid(
                "edit-last",
                "no previous FDM Toolkit feature found in this design yet: run a feature tool first",
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|e| invalid("edit-last", format!("invalid stored UTF-8: {e}")))?;
        let saved: Value = serde_json::from_str(&text)
            .map_err(|e| invalid("edit-last", format!("invalid stored JSON: {e}")))?;
        let entry = saved
            .get("entry")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("edit-last", "stored run has no entry name"))?;
        let params = saved.get("params").cloned().unwrap_or_else(|| json!({}));
        match forms::open(entry, &params.to_string()) {
            Ok(()) => Ok(json!({"opened": true, "entry": entry, "params": params}).to_string()),
            Err(_) => Ok(json!({
                "opened": false,
                "entry": entry,
                "params": params,
                "note": "Run Edit Last Part interactively in SolidCraft to reopen the pre-filled dialog."
            })
            .to_string()),
        }
    }

    fn fit_view(result: Result<String, PluginError>) -> Result<String, PluginError> {
        if result.is_ok() {
            let _ = commands::run("view.fit", "{}");
        }
        result
    }

    fn is_preview() -> bool {
        commands::run("plugin.preview", "{}")
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("preview")?.as_bool())
            .unwrap_or(false)
    }

    impl dialog_provider::Guest for Plugin {
        fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
            use_stored_language();
            match entry.as_str() {
                "heat-set-hole" => {
                    let values: Value = serde_json::from_str(&values)
                        .map_err(|e| invalid("values", e.to_string()))?;
                    Ok(heat_set::dialog_patches(&values, &stored()?).to_string())
                }
                "nut-pocket" => Ok(hinge::patches(
                    tolerance::active_clearance(&stored_tolerances()?),
                    nut::DEFAULT_CLEARANCE,
                )
                .to_string()),
                "knurl" => {
                    let values: Value = serde_json::from_str(&values)
                        .map_err(|e| invalid("values", e.to_string()))?;
                    Ok(knurl::dialog_patches(&values).to_string())
                }
                "printer-profile" => {
                    let values: Value = serde_json::from_str(&values)
                        .map_err(|e| invalid("values", e.to_string()))?;
                    Ok(store()?.edit_patches(&values).to_string())
                }
                "tolerance-test" => {
                    let values: Value = serde_json::from_str(&values)
                        .map_err(|e| invalid("values", e.to_string()))?;
                    Ok(insert_test::test_patches(&values, &stored()?).to_string())
                }
                "tolerance-save" => {
                    let values: Value = serde_json::from_str(&values)
                        .map_err(|e| invalid("values", e.to_string()))?;
                    let mut patches = store()?.clearance_patches(&values);
                    patches["hole"] = insert_test::save_patches(
                        &values,
                        &stored_value(INSERT_TEST_KEY)?,
                    )["hole"]
                        .take();
                    if patches["hole"].is_null()
                        && let Some(m) = patches.as_object_mut()
                    {
                        m.remove("hole");
                    }
                    Ok(patches.to_string())
                }
                "apply-clearance" => {
                    Ok(tolerance::apply_patches(&stored_tolerances()?).to_string())
                }
                "snap-fit" => Ok(hinge::patches(
                    tolerance::active_clearance(&stored_tolerances()?),
                    snap::DEFAULT_CLEARANCE,
                )
                .to_string()),
                "fit-pocket" => Ok(pocket::patches(tolerance::active_clearance(
                    &stored_tolerances()?,
                ))
                .to_string()),
                "pip-hinge" => {
                    // The living hinge has no clearance field to patch.
                    if parse(&values)?["type"] == "living" {
                        return Ok("{}".into());
                    }
                    Ok(hinge::patches(
                        tolerance::active_clearance(&stored_tolerances()?),
                        hinge::DEFAULT_CLEARANCE,
                    )
                    .to_string())
                }
                "teardrop-hole" => Ok(hinge::patches(
                    tolerance::active_clearance(&stored_tolerances()?),
                    teardrop::DEFAULT_CLEARANCE,
                )
                .to_string()),
                "counterbore-bridge" => Ok(hinge::patches(
                    tolerance::active_clearance(&stored_tolerances()?),
                    counterbore::DEFAULT_CLEARANCE,
                )
                .to_string()),
                _ => Ok("{}".into()),
            }
        }
    }

    /// A stored value; null when the key is absent or holds no JSON.
    fn stored_value(key: &str) -> Result<Value, PluginError> {
        Ok(user_storage::get(key)?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null))
    }

    fn store() -> Result<Store, PluginError> {
        Ok(Store::load(
            &stored_value(PROFILES_KEY)?,
            &stored_value(PRINTER_KEY)?,
            &stored_value(TOLERANCE_KEY)?,
            &stored_value(SIZES_KEY)?,
        ))
    }

    fn save_store(store: &Store) -> Result<(), PluginError> {
        user_storage::set(PROFILES_KEY, &store.to_json().to_string())
    }

    /// The active profile's saved insert dimensions.
    fn stored() -> Result<Value, PluginError> {
        Ok(store()?.sizes())
    }

    fn save_sizes(sizes: &Value) -> Result<(), PluginError> {
        let mut store = store()?;
        store.set_sizes(sizes);
        save_store(&store)
    }

    fn heat_set_hole(params: &Value) -> Result<String, PluginError> {
        let plan = heat_set::plan(params, &stored()?).map_err(from_plan)?;
        for call in &plan.calls {
            commands::run("solid.hole", &call.to_string())?;
        }
        if let Some(save) = &plan.save {
            save_sizes(save)?;
        }
        Ok(plan.reply.to_string())
    }

    fn nut_pocket(params: &Value) -> Result<String, PluginError> {
        let saved = tolerance::active_clearance(&stored_tolerances()?);
        let r = nut::request(params, saved).map_err(from_plan)?;
        for pick in &r.picks {
            let faces = parse(&commands::run(
                "model.faces",
                &json!({ "body": pick.body }).to_string(),
            )?)?;
            let n = label::face_normal(&faces, pick.index)
                .ok_or_else(|| invalid("faces", t("pick flat faces only")))?;
            let (x, y) =
                label::frame(n).ok_or_else(|| invalid("faces", t("pick flat faces only")))?;
            let sketch = parse(&commands::run(
                "sketch.create",
                &nut::sketch_call(pick, x, y).to_string(),
            )?)?;
            let id = sketch.get("sketch").cloned().unwrap_or(Value::Null);
            commands::run(
                "sketch.polygon.circumscribed",
                &nut::polygon_call(&r, &id).to_string(),
            )?;
            commands::run("sketch.finish", "{}")?;
            commands::run(
                "solid.extrude",
                &nut::extrude_call(&r, &pick.body, &id).to_string(),
            )?;
            if let Some(cut) = nut::screw_cut_call(&r, pick, n) {
                commands::run("solid.cylinder", &cut.to_string())?;
            }
        }
        Ok(nut::reply(&r).to_string())
    }

    fn nut_slot(params: &Value) -> Result<String, PluginError> {
        let saved = tolerance::active_clearance(&stored_tolerances()?);
        let r = nut::slot_request(params, saved).map_err(from_plan)?;
        for pick in &r.picks {
            let faces = parse(&commands::run(
                "model.faces",
                &json!({ "body": pick.body }).to_string(),
            )?)?;
            let n = label::face_normal(&faces, pick.index)
                .ok_or_else(|| invalid("faces", t("pick flat faces only")))?;
            let (x, y) =
                label::frame(n).ok_or_else(|| invalid("faces", t("pick flat faces only")))?;
            let (u, v) = nut::rotated_frame(x, y, r.angle);
            let sketch = parse(&commands::run(
                "sketch.create",
                &nut::slot_sketch_call(pick, n, u, v, r.slot_offset).to_string(),
            )?)?;
            let id = sketch.get("sketch").cloned().unwrap_or(Value::Null);
            commands::run("sketch.line", &nut::slot_line_call(&r, &id).to_string())?;
            commands::run("sketch.finish", "{}")?;
            commands::run(
                "solid.extrude",
                &nut::slot_extrude_call(&r, &pick.body, &id).to_string(),
            )?;
            for (cmd, call) in nut::slot_screw_calls(&r, pick, n) {
                commands::run(cmd, &call.to_string())?;
            }
        }
        Ok(nut::slot_reply(&r).to_string())
    }

    fn insert_boss(params: &Value) -> Result<String, PluginError> {
        let r = boss::request(params, &stored()?).map_err(from_plan)?;
        for pick in &r.picks {
            let faces = parse(&commands::run(
                "model.faces",
                &json!({ "body": pick.body }).to_string(),
            )?)?;
            let n = label::face_normal(&faces, pick.index)
                .ok_or_else(|| invalid("faces", t("pick flat faces only")))?;
            commands::run("solid.cylinder", &boss::cylinder_call(&r, pick, n).to_string())?;
            if let Some(cone) = boss::cone_call(&r, pick, n) {
                commands::run("solid.cone", &cone.to_string())?;
            }
            commands::run("solid.hole", &boss::hole_call(&r, pick, n).to_string())?;
        }
        Ok(boss::reply(&r).to_string())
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
                    &tf("{0}: face {1} of {2}", &[body, &(k + 1), &candidates.len()]),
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
        control::progress(1.0, &t("done"));
        Ok(json!({ "bodies": replies }).to_string())
    }

    /// Sets the language the user chose for this call; English when none is stored.
    fn use_stored_language() {
        let stored = user_storage::get(LANGUAGE_KEY).ok().flatten();
        i18n::set(i18n::from_stored(stored.as_deref()));
    }

    fn language(params: &Value) -> Result<String, PluginError> {
        let lang = match params.get("language") {
            None | Some(Value::Null) => Lang::En,
            Some(v) => v
                .as_str()
                .and_then(Lang::from_code)
                .ok_or_else(|| invalid("language", t("must be `en` or `de`")))?,
        };
        user_storage::set(LANGUAGE_KEY, &json!(lang.code()).to_string())?;
        i18n::set(lang);
        Ok(
            json!({ "language": lang.code(), "message": t("Plugin language: English") })
                .to_string(),
        )
    }

    /// The profiles' saved clearances, in the shape `tolerance` reads.
    fn stored_tolerances() -> Result<Value, PluginError> {
        Ok(store()?.clearances())
    }

    /// The name of the body a feature made, from its reply; `fallback` when it names none.
    fn created(reply: &str, fallback: &str) -> String {
        serde_json::from_str::<Value>(reply)
            .ok()
            .and_then(|v| {
                v.get("created_bodies")?
                    .get(0)?
                    .as_str()
                    .map(str::to_string)
            })
            .unwrap_or_else(|| fallback.to_string())
    }

    fn insert_plate(params: &Value, at: f64) -> Result<String, PluginError> {
        let p = insert_test::plate(params, &stored()?, at).map_err(from_plan)?;
        let plate = created(
            &commands::run("solid.box", &p.plate.to_string())?,
            insert_test::PLATE,
        );
        let calls = p.holes.iter().map(|c| ("solid.hole", c));
        for (command, call) in calls.chain(p.dots.iter().map(|c| ("solid.cylinder", c))) {
            let mut call = call.clone();
            call["targets"] = json!([plate]);
            commands::run(command, &call.to_string())?;
        }
        // The live preview must not replace the plate the user printed.
        if !is_preview() {
            user_storage::set(INSERT_TEST_KEY, &p.last.to_string())?;
        }
        Ok(insert_test::reply(&p, &plate).to_string())
    }

    fn tolerance_test(params: &Value) -> Result<String, PluginError> {
        let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let max_x = boxes.iter().map(|(_, b)| b.max[0]).reduce(f64::max);
        let at = tolerance::origin(max_x);
        if insert_test::wanted(params, "test").map_err(from_plan)? {
            return insert_plate(params, at);
        }
        let c = tolerance::coupon(params, at).map_err(from_plan)?;
        let plate = created(
            &commands::run("solid.box", &c.plate.to_string())?,
            tolerance::PLATE,
        );
        for cut in &c.cuts {
            let mut cut = cut.clone();
            cut["targets"] = json!([plate]);
            commands::run("solid.cylinder", &cut.to_string())?;
        }
        let pin = created(
            &commands::run("solid.cylinder", &c.pin.to_string())?,
            tolerance::PIN,
        );
        Ok(tolerance::coupon_reply(&c, &plate, &pin).to_string())
    }

    fn elephant_foot(params: &Value) -> Result<String, PluginError> {
        let request = bottom::request(params).map_err(from_plan)?;
        let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let print_faces = parse(&commands::run("body.print_faces", "{}")?)?;
        let mut replies = Vec::with_capacity(request.bodies.len());
        for body in &request.bodies {
            let bbox = boxes
                .iter()
                .find(|(n, _)| n == body)
                .map(|(_, b)| *b)
                .ok_or_else(|| invalid("bodies", tf("no body named `{0}`", &[body])))?;
            let faces = parse(&commands::run(
                "model.faces",
                &json!({ "body": body }).to_string(),
            )?)?;
            let print_face = preflight::print_face(&print_faces, body);
            let down = match &print_face {
                Some(f) => preflight::up_from_faces(&faces, f).map(|u| [-u[0], -u[1], -u[2]]),
                None => Some([0.0, 0.0, -1.0]),
            };
            let bottom = down
                .map(|d| bottom::bottom_faces(&faces, d, print_face.as_deref(), bbox.min[2]))
                .unwrap_or_default();
            let edges = if bottom.is_empty() {
                Vec::new()
            } else {
                let reply = parse(&commands::run(
                    "model.edges",
                    &json!({ "body": body }).to_string(),
                )?)?;
                bottom::bottom_edges(&reply, &bottom)
            };
            if !edges.is_empty() {
                // One feature for all edges. A refused command discards the whole run, even when
                // caught, so there is no retry edge by edge: the host's reason reaches the user.
                let all = bottom::chamfer_call(body, &edges, request.size);
                commands::run("solid.chamfer", &all.to_string())?;
            }
            log::log(
                Level::Info,
                &bottom::summary(body, request.size, edges.len()),
            );
            replies.push(bottom::body_reply(
                body,
                request.size,
                edges.len(),
                bottom.len(),
            ));
        }
        Ok(json!({ "bodies": replies }).to_string())
    }

    fn arrange_on_plate(params: &Value) -> Result<String, PluginError> {
        let r = arrange::request(params).map_err(from_plan)?;
        let p = profile()?;
        let all = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let mut boxes = Vec::with_capacity(r.bodies.len());
        for body in &r.bodies {
            let b = all
                .iter()
                .find(|(n, _)| n == body)
                .map(|(_, b)| *b)
                .ok_or_else(|| invalid("bodies", tf("no body named `{0}`", &[body])))?;
            boxes.push((body.clone(), b));
        }
        let places = arrange::layout(&boxes, (p.bed_x, p.bed_y), r.spacing);
        for place in &places {
            if let Some(call) = arrange::move_call(place) {
                commands::run("solid.move", &call.to_string())?;
            }
        }
        Ok(arrange::reply(&places).to_string())
    }

    fn knurl_face(params: &Value) -> Result<String, PluginError> {
        let r = knurl::request(params).map_err(from_plan)?;
        let body = json!({ "body": r.body }).to_string();
        let faces = parse(&commands::run("model.faces", &body)?)?;
        let round = knurl::round_face(&faces, r.index)
            .ok_or_else(|| invalid("face", t("pick one point on a round outer face")))?;
        // A bore would get splines, not grip: the point just off the face must be outside.
        let probe = knurl::probe(&round, r.point)
            .ok_or_else(|| invalid("face", t("pick one point on a round outer face")))?;
        let classified = parse(&commands::run(
            "inspect.classify_points",
            &json!({ "body": r.body, "points": [probe] }).to_string(),
        )?)?;
        if split::inside(&classified).first() != Some(&false) {
            return Err(invalid("face", t("pick an outer face, not a hole")));
        }
        let edges = parse(&commands::run("model.edges", &body)?)?;
        let range = knurl::extent(&edges, &round)
            .ok_or_else(|| invalid("face", t("pick one point on a round outer face")))?;
        if r.style == knurl::Style::Diamond {
            return knurl_diamonds(&r, &round, range);
        }
        let mut k_req = r.clone();
        if is_preview() {
            k_req.pitch = (r.pitch * 3.0).min(12.0);
        }
        let k = knurl::plan(&k_req, &round, range)
            .or_else(|_| knurl::plan(&r, &round, range))
            .map_err(from_plan)?;
        let groove = commands::run("solid.cylinder", &k.groove.to_string())?;
        let name = parse(&groove)?
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Knurl groove")
            .to_string();
        commands::run(
            "solid.pattern.circular",
            &knurl::pattern_call(&k, &name).to_string(),
        )?;
        Ok(knurl::reply(&r, &k).to_string())
    }

    fn knurl_diamonds(
        r: &knurl::Request,
        round: &knurl::Round,
        range: (f64, f64),
    ) -> Result<String, PluginError> {
        let d = knurl::plan_diamonds(r, round, range).map_err(from_plan)?;
        // Diamonds need the whole face: one over a cross hole, a flat or a slot would hang in the
        // air, and one under a neighbouring wall would run into it.
        for (points, wanted) in [(&d.under, true), (&d.above, false)] {
            for some in points.chunks(256) {
                let classified = parse(&commands::run(
                    "inspect.classify_points",
                    &json!({ "body": r.body, "points": some }).to_string(),
                )?)?;
                let inside = split::inside(&classified);
                if inside.len() != some.len() || inside.iter().any(|i| *i != wanted) {
                    return Err(invalid(
                        "face",
                        t(
                            "diamonds need a face that is round all the way, without holes, flats or slots",
                        ),
                    ));
                }
            }
        }
        commands::run("solid.offset_face", &d.offset.to_string())?;
        let mut features = Vec::new();
        for column in &d.columns {
            let sketch = parse(&commands::run("sketch.create", &column.sketch.to_string())?)?;
            let id = sketch.get("sketch").cloned().unwrap_or(Value::Null);
            for corners in &column.outlines {
                commands::run(
                    "sketch.line",
                    &knurl::outline_call(&id, corners).to_string(),
                )?;
            }
            commands::run("sketch.finish", "{}")?;
            let made = parse(&commands::run(
                "solid.extrude",
                &knurl::extrude_call(r, column, &id).to_string(),
            )?)?;
            features.push(
                made.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Knurl diamonds")
                    .to_string(),
            );
        }
        // The pattern takes most of the time, so a preview shows the first two columns only.
        if !is_preview() {
            commands::run(
                "solid.pattern.circular",
                &knurl::diamond_pattern_call(&d, &features).to_string(),
            )?;
        }
        Ok(knurl::diamond_reply(r, &d).to_string())
    }

    fn living_hinge(params: &Value) -> Result<String, PluginError> {
        let r = flex::request(params).map_err(from_plan)?;
        let faces = parse(&commands::run(
            "model.faces",
            &json!({ "body": r.body }).to_string(),
        )?)?;
        if !flex::points_up(&faces, r.index) {
            return Err(invalid(
                "face",
                t("pick the top face: the thin web must lie on the plate"),
            ));
        }
        let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let bbox = boxes
            .iter()
            .find(|(n, _)| *n == r.body)
            .map(|(_, b)| *b)
            .ok_or_else(|| invalid("face", tf("no body named `{0}`", &[&r.body])))?;
        for (command, call) in flex::cuts(&r, &bbox).map_err(from_plan)? {
            commands::run(command, &call.to_string())?;
        }
        Ok(flex::reply(&r).to_string())
    }

    fn lightweight_pattern(params: &Value) -> Result<String, PluginError> {
        let r = pattern::request(params).map_err(from_plan)?;
        let faces = parse(&commands::run(
            "model.faces",
            &json!({ "body": r.body }).to_string(),
        )?)?;
        let (n, centre, area) =
            pattern::face(&faces, r.index).ok_or_else(|| invalid("face", t("pick a flat face")))?;
        pattern::check(&r, area).map_err(from_plan)?;
        let print_faces = parse(&commands::run("body.print_faces", "{}")?)?;
        let up = preflight::print_face(&print_faces, &r.body)
            .and_then(|f| preflight::up_from_faces(&faces, &f))
            .unwrap_or([0.0, 0.0, 1.0]);
        let lie = pattern::lie(n, up);
        let (x, y) = pattern::frame(n, up).ok_or_else(|| invalid("face", t("pick a flat face")))?;
        let wall = if r.depth > 0.0 {
            None
        } else {
            let classes = parse(&commands::run(
                "inspect.classify_points",
                &pattern::probe(&r, n).to_string(),
            )?)?;
            pattern::wall_depth(&classes).map_err(from_plan)?
        };
        let depth = pattern::cut_depth(&r, wall);
        let before = pattern::volume(&parse(&commands::run("inspect.measure", "{}")?)?, &r.body);
        let sketch = parse(&commands::run(
            "sketch.create",
            &pattern::sketch_call(centre, x, y).to_string(),
        )?)?;
        let id = sketch.get("sketch").cloned().unwrap_or(Value::Null);
        commands::run("sketch.project", &pattern::project_call(&r).to_string())?;
        commands::run("sketch.finish", "{}")?;
        let mut grid_req = r.clone();
        if is_preview() {
            grid_req.size = (r.size * 2.0).min(60.0);
        }
        commands::run(
            "solid.cell_grid",
            &pattern::grid_call(&grid_req, &id, lie, depth).to_string(),
        )?;
        let after = pattern::volume(&parse(&commands::run("inspect.measure", "{}")?)?, &r.body);
        let density = profile()?.density;
        Ok(pattern::reply(&r, lie, depth, before, after, density).to_string())
    }

    fn snap_fit(params: &Value) -> Result<String, PluginError> {
        let r = snap::request(params).map_err(from_plan)?;
        let normal = |pick: &snap::Pick, key: &str| -> Result<([f64; 3], Value), PluginError> {
            let faces = parse(&commands::run(
                "model.faces",
                &json!({ "body": pick.body }).to_string(),
            )?)?;
            let n = label::face_normal(&faces, pick.index)
                .ok_or_else(|| invalid(key, t("pick a flat face")))?;
            Ok((n, faces))
        };
        let (n_arm, arm_faces) = normal(&r.arm, "arm_face")?;
        let (n_wall, _) = normal(&r.wall, "wall_face")?;
        let (c, source) = snap::clearance(&r, tolerance::active_clearance(&stored_tolerances()?));
        let plan = snap::plan(&r, n_arm, n_wall, c).map_err(from_plan)?;
        let classes = parse(&commands::run(
            "inspect.classify_points",
            &snap::probe(&r, &plan).to_string(),
        )?)?;
        let depth = snap::window_depth(&r, &plan, &classes).map_err(from_plan)?;
        let print_faces = parse(&commands::run("body.print_faces", "{}")?)?;
        let up = preflight::print_face(&print_faces, &r.arm.body)
            .and_then(|f| preflight::up_from_faces(&arm_faces, &f))
            .unwrap_or([0.0, 0.0, 1.0]);
        commands::run("plastic.snap_fit", &snap::arm_call(&r, &plan).to_string())?;
        commands::run(
            "solid.box",
            &snap::window_call(&r, &plan, depth).to_string(),
        )?;
        Ok(snap::reply(&r, &plan, source, depth, up).to_string())
    }

    fn flexure_part(params: &Value) -> Result<String, PluginError> {
        let r = flexure::request(params).map_err(from_plan)?;
        let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let max_x = boxes.iter().map(|(_, b)| b.max[0]).reduce(f64::max);
        let mut name = String::new();
        for (i, mut call) in flexure::box_calls(&r, tolerance::origin(max_x))
            .into_iter()
            .enumerate()
        {
            if i > 0 {
                call["targets"] = json!([name]);
            }
            let reply = commands::run("solid.box", &call.to_string())?;
            if i == 0 {
                let fallback = call["body_name"].as_str().unwrap_or(flexure::SPRING);
                name = created(&reply, fallback);
            }
        }
        Ok(flexure::reply(&r, &name).to_string())
    }

    fn cable_channel(params: &Value) -> Result<String, PluginError> {
        let r = cable::request(params).map_err(from_plan)?;
        let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let max_x = boxes.iter().map(|(_, b)| b.max[0]).reduce(f64::max);
        let (mut channel, mut lid) = (String::new(), None);
        for step in cable::steps(&r, tolerance::origin(max_x)) {
            let mut call = step.params.clone();
            if !step.creates {
                let target = match step.part {
                    cable::Part::Channel => channel.clone(),
                    cable::Part::Lid => lid.clone().unwrap_or_default(),
                };
                call["targets"] = json!([target]);
            }
            let reply = commands::run(step.command, &call.to_string())?;
            if step.creates {
                match step.part {
                    cable::Part::Channel => channel = created(&reply, cable::CHANNEL),
                    cable::Part::Lid => lid = Some(created(&reply, cable::LID_NAME)),
                }
            }
        }
        let p = profile()?;
        let bed = p.bed_x.max(p.bed_y);
        Ok(cable::reply(&r, &channel, lid.as_deref(), bed).to_string())
    }

    fn fit_pocket(params: &Value) -> Result<String, PluginError> {
        let r = pocket::request(params).map_err(from_plan)?;
        let before = parse(&commands::run("inspect.measure", "{}")?)?;
        let (holder, part) = pocket::boxes(&r, &split::bboxes(&before)).map_err(from_plan)?;
        let (c, source) = pocket::clearance(&r, tolerance::active_clearance(&stored_tolerances()?));
        commands::run("solid.combine", &pocket::combine_call(&r, c).to_string())?;
        let opening = pocket::opening_call(&r, c, &holder, &part);
        if let Some(call) = &opening {
            commands::run("solid.box", &call.to_string())?;
        }
        let after = parse(&commands::run("inspect.measure", "{}")?)?;
        let removed = pattern::volume(&before, &r.holder)
            .zip(pattern::volume(&after, &r.holder))
            .map(|(b, a)| b - a);
        let enclosed = opening.is_none() && pocket::enclosed(&holder, &part, c);
        Ok(pocket::reply(&r, c, source, opening.is_some(), enclosed, removed).to_string())
    }

    fn hose_barb(params: &Value) -> Result<String, PluginError> {
        let r = hose::request(params).map_err(from_plan)?;
        let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let max_x = boxes.iter().map(|(_, b)| b.max[0]).reduce(f64::max);
        let (mut barb, mut hex, mut sketch) = (String::new(), String::new(), Value::Null);
        for step in hose::steps(&r, tolerance::origin(max_x)) {
            let mut call = step.params.clone();
            let own = match step.part {
                hose::Part::Barb => barb.clone(),
                hose::Part::Hex => hex.clone(),
            };
            match step.command {
                "solid.chamfer" => call["body"] = json!(own),
                "solid.combine" => {
                    call["target"] = json!(barb);
                    call["tools"] = json!([hex]);
                }
                c if !step.creates && c.starts_with("solid.") => call["targets"] = json!([own]),
                _ => {}
            }
            if call.get("sketch").is_some_and(Value::is_null) {
                call["sketch"] = sketch.clone();
            }
            let reply = commands::run(step.command, &call.to_string())?;
            if step.creates {
                match step.part {
                    hose::Part::Barb => barb = created(&reply, hose::BODY),
                    hose::Part::Hex => hex = created(&reply, hose::HEX_BODY),
                }
            }
            if step.command == "sketch.create" {
                sketch = parse(&reply)?.get("sketch").cloned().unwrap_or(Value::Null);
            }
        }
        Ok(hose::reply(&r, &barb).to_string())
    }

    fn part_label(params: &Value) -> Result<String, PluginError> {
        let l = label::request(params).map_err(from_plan)?;
        let faces = parse(&commands::run(
            "model.faces",
            &json!({ "body": l.body }).to_string(),
        )?)?;
        let n = label::face_normal(&faces, l.index)
            .ok_or_else(|| invalid("face", t("pick a flat face")))?;
        if let Some(areas) = &l.areas {
            let query = json!({ "sketch_counts": true, "timeline": false, "bodies": false });
            let doc = parse(&commands::run("document.inspect", &query.to_string())?)?;
            let plane = label::sketch_plane(&doc, areas.sketch)
                .ok_or_else(|| invalid("profiles", t("pick areas of a flat sketch")))?;
            return colour_inlay(&l, &json!(areas.sketch), plane, n, None);
        }
        let (x, y) = label::frame(n).ok_or_else(|| invalid("face", t("pick a flat face")))?;
        let text = if l.text.is_empty() {
            l.body.clone()
        } else {
            l.text.clone()
        };
        let sketch = parse(&commands::run(
            "sketch.create",
            &label::sketch_call(&l, x, y).to_string(),
        )?)?;
        let id = sketch.get("sketch").cloned().unwrap_or(Value::Null);
        commands::run(
            "sketch.text",
            &label::text_call(&text, l.height, &l.font).to_string(),
        )?;
        let finished = parse(&commands::run("sketch.finish", "{}")?)?;
        if l.relief == label::Relief::Inlay {
            return colour_inlay(&l, &id, (l.point, n), n, Some(&text));
        }
        commands::run("solid.emboss", &label::emboss_call(&l, &id).to_string())?;
        let profiles = finished.get("profiles").and_then(Value::as_u64);
        Ok(label::reply(&l, &text, profiles).to_string())
    }

    /// The sketch's areas as a body of their own, flush in the face, for a second filament.
    fn colour_inlay(
        l: &label::Label,
        sketch: &Value,
        plane: ([f64; 3], [f64; 3]),
        n: [f64; 3],
        text: Option<&str>,
    ) -> Result<String, PluginError> {
        let call = label::inlay_call(l, sketch, plane, n).map_err(from_plan)?;
        let made = commands::run("solid.extrude", &call.to_string())?;
        let inlay = created(&made, "Inlay");
        for call in label::fit_calls(l, &inlay) {
            commands::run("solid.combine", &call.to_string())?;
        }
        commands::run(
            "appearance.assign",
            &label::colour_call(l, &inlay).to_string(),
        )?;
        Ok(label::inlay_reply(l, &inlay, text).to_string())
    }

    fn teardrop_hole(params: &Value) -> Result<String, PluginError> {
        let saved = tolerance::active_clearance(&stored_tolerances()?);
        let r = teardrop::request(params, saved).map_err(from_plan)?;
        for pick in &r.picks {
            let faces = parse(&commands::run(
                "model.faces",
                &json!({ "body": pick.body }).to_string(),
            )?)?;
            let n = label::face_normal(&faces, pick.index)
                .ok_or_else(|| invalid("faces", t("pick flat faces only")))?;
            let (x, y) =
                label::frame(n).ok_or_else(|| invalid("faces", t("pick flat faces only")))?;
            let (u, v) = teardrop::rotate_frame(x, y, r.angle);
            commands::run("solid.cylinder", &teardrop::cylinder_call(&r, pick, n).to_string())?;
            if let Some(ch) = teardrop::chamfer_call(&r, pick, n) {
                commands::run("solid.cone", &ch.to_string())?;
            }
            let sketch = parse(&commands::run(
                "sketch.create",
                &teardrop::roof_sketch_call(pick, u, v).to_string(),
            )?)?;
            let id = sketch.get("sketch").cloned().unwrap_or(Value::Null);
            commands::run("sketch.line", &teardrop::roof_line_call(&r, &id).to_string())?;
            commands::run("sketch.finish", "{}")?;
            commands::run(
                "solid.extrude",
                &teardrop::roof_extrude_call(&r, &pick.body, &id).to_string(),
            )?;
        }
        Ok(teardrop::reply(&r).to_string())
    }

    fn counterbore_bridge(params: &Value) -> Result<String, PluginError> {
        let saved = tolerance::active_clearance(&stored_tolerances()?);
        let r = counterbore::request(params, saved).map_err(from_plan)?;
        for pick in &r.picks {
            let faces = parse(&commands::run(
                "model.faces",
                &json!({ "body": pick.body }).to_string(),
            )?)?;
            let n = label::face_normal(&faces, pick.index)
                .ok_or_else(|| invalid("faces", t("pick flat faces only")))?;
            commands::run("solid.cylinder", &counterbore::head_cut_call(&r, pick, n).to_string())?;
            commands::run("solid.cylinder", &counterbore::shank_cut_call(&r, pick, n).to_string())?;
        }
        Ok(counterbore::reply(&r).to_string())
    }

    fn pip_hinge(params: &Value) -> Result<String, PluginError> {
        let saved = tolerance::active_clearance(&stored_tolerances()?);
        let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let max_x = boxes.iter().map(|(_, b)| b.max[0]).reduce(f64::max);
        let h = hinge::plan(params, tolerance::origin(max_x), saved).map_err(from_plan)?;
        let (mut a, mut b) = (hinge::LEAF_A.to_string(), hinge::LEAF_B.to_string());
        for step in &h.steps {
            let mut call = step.params.clone();
            if let Some(leaf) = step.target {
                let name = if leaf == hinge::Leaf::A { &a } else { &b };
                call["targets"] = json!([name]);
            }
            let reply = commands::run(step.command, &call.to_string())?;
            match step.creates {
                Some(hinge::Leaf::A) => a = created(&reply, hinge::LEAF_A),
                Some(hinge::Leaf::B) => b = created(&reply, hinge::LEAF_B),
                None => {}
            }
        }
        let check = json!({ "bodies": [a], "against": [b], "nearest": 1 });
        let measured = commands::run("inspect.clearance", &check.to_string())
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|r| hinge::measured_gap(&r, &a, &b));
        log::log(
            Level::Info,
            &tf(
                "Print-in-place hinge with {0} mm clearance",
                &[&i18n::decimal(h.clearance, 2)],
            ),
        );
        Ok(hinge::reply(&h, &a, &b, measured).to_string())
    }

    fn printable_edges(params: &Value) -> Result<String, PluginError> {
        let bodies = split::bodies(params).map_err(from_plan)?;
        let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
        let print_faces = parse(&commands::run("body.print_faces", "{}")?)?;
        let mut replies = Vec::with_capacity(bodies.len());
        for body in &bodies {
            if !boxes.iter().any(|(n, _)| n == body) {
                return Err(invalid("bodies", tf("no body named `{0}`", &[body])));
            }
            let faces = parse(&commands::run(
                "model.faces",
                &json!({ "body": body }).to_string(),
            )?)?;
            let up = preflight::print_face(&print_faces, body)
                .and_then(|f| preflight::up_from_faces(&faces, &f))
                .unwrap_or([0.0, 0.0, 1.0]);
            let report = parse(&commands::run(
                "inspect.overhang.report",
                &json!({ "body": body, "direction": up, "angle": rounds::LIMIT_DEG }).to_string(),
            )?)?;
            let plan = if rounds::overhanging(&report).is_empty() {
                rounds::Plan::default()
            } else {
                let edges = parse(&commands::run(
                    "model.edges",
                    &json!({ "body": body }).to_string(),
                )?)?;
                rounds::plan(&faces, &edges, &report, up)
            };
            // A refused command discards the whole run, so each step is one call: the plan has
            // already left out the rounds the host would not delete.
            if !plan.convert.is_empty() {
                let points: Vec<[f64; 3]> = plan.convert.iter().map(|c| c.face_point).collect();
                commands::run(
                    "face.delete",
                    &rounds::delete_call(body, &points).to_string(),
                )?;
                let all: Vec<&rounds::Conversion> = plan.convert.iter().collect();
                for (width, points) in rounds::by_width(&all) {
                    let call = rounds::chamfer_call(body, &points, width);
                    commands::run("solid.chamfer", &call.to_string())?;
                }
            }
            log::log(Level::Info, &rounds::summary(body, plan.convert.len()));
            replies.push(rounds::body_reply(body, &plan));
        }
        Ok(json!({ "bodies": replies }).to_string())
    }

    fn split_for_printer(params: &Value) -> Result<String, PluginError> {
        let request = split::request(params).map_err(from_plan)?;
        let p = profile()?;
        let clearance =
            tolerance::active_clearance(&stored_tolerances()?).unwrap_or(split::DEFAULT_CLEARANCE);
        let total = request.bodies.len() as f32;
        let mut replies = Vec::with_capacity(request.bodies.len());
        for (i, body) in request.bodies.iter().enumerate() {
            let measure = parse(&commands::run("inspect.measure", "{}")?)?;
            let closed = split::closed(&measure, body);
            let boxes = split::bboxes(&measure);
            let bbox = boxes
                .iter()
                .find(|(n, _)| n == body)
                .map(|(_, b)| *b)
                .ok_or_else(|| invalid("bodies", tf("no body named `{0}`", &[body])))?;
            let plan = split::plan(&bbox, &p, &request).map_err(from_plan)?;
            let planes = plan.all();
            let hole = split::hole(&request, &p, clearance, &plan, &bbox).filter(|_| closed);
            let no_dowels = split::no_dowels(&request, &plan, hole, closed);
            let steps = (2 * planes.len()).max(1) as f32;
            let mut step = 0.0;
            let mut tick = |what: &str| -> Result<(), PluginError> {
                if control::cancelled() {
                    return Err(PluginError::Cancelled);
                }
                control::progress((i as f32 + step / steps) / total, &tf(what, &[body]));
                step += 1.0;
                Ok(())
            };
            let mut dowels = 0;
            let mut faces_without = 0;
            if let Some((diameter, depth)) = hole {
                for &(axis, at) in &planes {
                    tick("{0}: dowel holes")?;
                    for cell in split::cells(&bbox, &plan, axis, split::keep(depth)) {
                        let mut chosen = Vec::new();
                        for grid in split::GRIDS {
                            let candidates =
                                split::candidates(axis, at, cell, diameter, depth, grid);
                            let mut ok = Vec::new();
                            for call in split::classify_calls(body, &candidates) {
                                ok.extend(split::inside(&parse(&commands::run(
                                    "inspect.classify_points",
                                    &call.to_string(),
                                )?)?));
                            }
                            let found = split::choose(&candidates, &ok);
                            if found.len() > chosen.len() {
                                chosen = found;
                            }
                            if chosen.len() >= 2 {
                                break;
                            }
                        }
                        if chosen.is_empty() {
                            faces_without += 1;
                        }
                        for center in chosen {
                            let call = split::drill_call(body, axis, center, diameter, depth);
                            commands::run("solid.cylinder", &call.to_string())?;
                            dowels += 1;
                        }
                    }
                }
            }
            let mut pieces = vec![body.clone()];
            for &(axis, at) in &planes {
                tick("{0}: splitting")?;
                let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
                for piece in split::crossed(&pieces, &boxes, axis, at) {
                    let reply = parse(&commands::run(
                        "solid.split_body",
                        &split::split_call(&piece, axis, at).to_string(),
                    )?)?;
                    pieces.extend(split::created(&reply));
                }
            }
            let boxes = split::bboxes(&parse(&commands::run("inspect.measure", "{}")?)?);
            let reply = split::body_reply(
                body,
                &plan,
                &pieces,
                &boxes,
                dowels,
                faces_without,
                hole,
                &request,
                no_dowels,
            );
            log::log(
                Level::Info,
                &tf(
                    "{0}: {1} piece(s), {2} dowel hole(s)",
                    &[body, &pieces.len(), &dowels],
                ),
            );
            replies.push(reply);
        }
        control::progress(1.0, &t("done"));
        Ok(json!({ "bodies": replies }).to_string())
    }

    fn profile() -> Result<Profile, PluginError> {
        Ok(store()?.printer())
    }

    fn printer_profile(params: &Value) -> Result<String, PluginError> {
        if params["action"] == "language" {
            return language(params);
        }
        let mut store = store()?;
        let reply = store.edit(params).map_err(from_plan)?;
        save_store(&store)?;
        // Update an open panel; without one the profile is still saved.
        let _ = refresh(false);
        Ok(reply.to_string())
    }

    /// Measures every body and fills the Preflight panel.
    /// Measures every body for the panel; `with_gaps` also finds each body's nearest other.
    fn print_notes(params: &Value) -> Result<String, PluginError> {
        let wanted = notes::request(params).map_err(from_plan)?;
        let p = profile()?;
        let (rows, _) = measure_rows(&p)?;
        let picked = notes::pick(&rows, &wanted).map_err(from_plan)?;
        let reply = notes::reply(&picked, &p);
        if let Some(text) = reply.get("text").and_then(Value::as_str) {
            log::log(Level::Info, text);
        }
        Ok(reply.to_string())
    }

    fn refresh(with_gaps: bool) -> Result<String, PluginError> {
        let store = store()?;
        let p = store.printer();
        let (mut rows, closed) = measure_rows(&p)?;
        let clearance = tolerance::active_clearance(&store.clearances());
        if with_gaps && (2..=preflight::MAX_BODIES).contains(&closed.len()) {
            let call =
                json!({ "bodies": closed, "nearest": 1, "clearance": clearance.unwrap_or(0.0) });
            if let Some(reply) = commands::run("inspect.clearance", &call.to_string())
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            {
                for (name, gap) in preflight::gaps(&reply) {
                    if let Some(row) = rows.iter_mut().find(|r| r.body == name) {
                        preflight::add_gap(row, gap, clearance);
                    }
                }
            }
        }
        ui::clear_data(PANEL)?;
        ui::set_data(PANEL, &to_data(preflight::panel_data(&rows, store.active(), &p, clearance)))?;
        Ok(preflight::reply(&rows).to_string())
    }

    /// Runs the suggested fix for one body, then refreshes the panel. The body's row is measured
    /// again first, so the fix follows the design as it is now, not the last refresh.
    fn preflight_fix(params: &Value) -> Result<String, PluginError> {
        let body = preflight::fix_target(params).map_err(from_plan)?;
        let p = profile()?;
        let (rows, _) = measure_rows(&p)?;
        let row = rows
            .iter()
            .find(|r| r.body == body)
            .ok_or_else(|| invalid("body", tf("no body named `{0}`", &[&body])))?;
        let fix = preflight::suggested_fix(row);
        let bodies = json!({ "bodies": [{ "type": "body", "name": body }] });
        let result = match fix {
            preflight::Fix::Orient => {
                let mut call = bodies;
                call["apply"] = json!(true);
                orient_for_print(&call)?
            }
            preflight::Fix::PrintableEdges => printable_edges(&bodies)?,
            preflight::Fix::Split => split_for_printer(&bodies)?,
            preflight::Fix::None => {
                return Err(invalid(
                    "row",
                    tf(
                        "{0}: nothing to fix automatically ({1})",
                        &[&body, &t(row.status)],
                    ),
                ));
            }
        };
        log::log(
            Level::Info,
            &tf("{0}: {1}", &[&body, &t(fix.label())]),
        );
        let after = refresh(false)?;
        // SolidCraft reports this change to the panel's listener after the run, with the token the
        // design has now.
        user_storage::set(FIXED_KEY, &design_state::get_token()?)?;
        Ok(json!({
            "body": body,
            "fix": fix.code(),
            "result": parse(&result)?,
            "preflight": parse(&after)?,
        })
        .to_string())
    }

    /// One Preflight row per body, without the gap check, and the names of the closed bodies.
    fn measure_rows(p: &Profile) -> Result<(Vec<preflight::Row>, Vec<String>), PluginError> {
        let measure = parse(&commands::run("inspect.measure", "{}")?)?;
        let bodies = preflight::bodies(&measure);
        let print_faces = if bodies.is_empty() {
            Value::Null
        } else {
            parse(&commands::run("body.print_faces", "{}")?)?
        };
        let mut rows = Vec::with_capacity(bodies.len());
        for body in &bodies {
            if !body.closed {
                rows.push(preflight::row(body, None, [0.0, 0.0, 1.0], None, p));
                continue;
            }
            let face = preflight::print_face(&print_faces, &body.name);
            let up = match &face {
                Some(f) => {
                    let faces = parse(&commands::run(
                        "model.faces",
                        &json!({ "body": body.name }).to_string(),
                    )?)?;
                    preflight::up_from_faces(&faces, f).unwrap_or([0.0, 0.0, 1.0])
                }
                None => [0.0, 0.0, 1.0],
            };
            let along = commands::run(
                "inspect.overhang.report",
                &json!({ "body": body.name, "direction": up }).to_string(),
            )
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            let against = if preflight::is_plus_z(up) {
                None
            } else {
                commands::run(
                    "inspect.overhang.report",
                    &json!({ "body": body.name, "direction": [-up[0], -up[1], -up[2]] })
                        .to_string(),
                )
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            };
            let overhang = along
                .as_ref()
                .and_then(|a| preflight::overhang(a, against.as_ref()));
            rows.push(preflight::row(body, face.as_deref(), up, overhang, p));
        }
        let closed = bodies
            .iter()
            .filter(|b| b.closed)
            .map(|b| b.name.clone())
            .collect();
        Ok((rows, closed))
    }

    fn to_data(cells: Vec<(String, preflight::Cell)>) -> Vec<craft::plugin::types::Datum> {
        cells
            .into_iter()
            .map(|(path, cell)| craft::plugin::types::Datum {
                path,
                value: match cell {
                    preflight::Cell::Text(t) => Cell::Text(t),
                    preflight::Cell::Number(n) => Cell::Number(n),
                },
            })
            .collect()
    }

    impl ui_provider::Guest for Plugin {
        fn describe() -> ui::Declarations {
            declarations()
        }
        fn on_event(_event: ui::UiEvent) -> Result<(), PluginError> {
            Ok(())
        }
        fn on_enter(_workspace: String) -> Result<(), PluginError> {
            Ok(())
        }
        fn on_exit(_workspace: String) -> Result<(), PluginError> {
            Ok(())
        }
    }

    /// The same panel as `runtime.ui` in plugin.json.
    fn declarations() -> ui::Declarations {
        use ui::{
            ButtonSpec, Column, Declarations, DockZone, Field, FieldKind, FormSpec, Layout, Node,
            PanelSpec, SelectionMode, TableSpec, Widget,
        };
        let column = |key: &str, label: &str| Column {
            key: key.into(),
            label: label.into(),
            unit: None,
        };
        let text_field = |key: &str, label: &str| Field {
            key: key.into(),
            label: label.into(),
            kind: FieldKind::Text,
            choices: Vec::new(),
            on_change: None,
        };
        Declarations {
            ui_version: 1,
            panels: vec![PanelSpec {
                id: PANEL.into(),
                title: "Preflight".into(),
                zones: vec![DockZone::Bottom, DockZone::Right],
                layout: Layout {
                    root: 0,
                    nodes: vec![
                        Node {
                            widget: Widget::Group(vec![1, 2, 3]),
                        },
                        Node {
                            widget: Widget::Toolbar(vec![
                                ButtonSpec {
                                    label: "Refresh".into(),
                                    icon: None,
                                    // `preflight` refreshes and keeps the panel shown.
                                    entry: "preflight".into(),
                                },
                                ButtonSpec {
                                    label: "Check gaps".into(),
                                    icon: None,
                                    entry: "preflight-gaps".into(),
                                },
                                ButtonSpec {
                                    label: "Fix selected".into(),
                                    icon: None,
                                    entry: "preflight-fix".into(),
                                },
                            ]),
                        },
                        Node {
                            widget: Widget::Table(TableSpec {
                                bind: "/bodies".into(),
                                row_id: "id".into(),
                                columns: vec![
                                    column("body", "Body"),
                                    column("status", "Status"),
                                    column("fix", "Suggested fix"),
                                    column("orientation", "Orientation"),
                                    column("size", "Size mm"),
                                    column("fit", "Build volume"),
                                    column("overhang", "Overhang mm²"),
                                    column("gap", "Nearest body mm"),
                                    column("volume", "Volume cm³"),
                                    column("filament_g", "Filament g"),
                                    column("filament_m", "Filament m"),
                                    column("cost", "Cost"),
                                ],
                                // One row is picked for Fix selected, which gets it as `row`.
                                select: SelectionMode::Single,
                                // Names the listener's entry so it stays out of the Plugins menu;
                                // the entry ignores a pick (`preflight::is_ui_event`).
                                on_select: Some("preflight-changed".into()),
                                on_edit: None,
                            }),
                        },
                        Node {
                            widget: Widget::Form(FormSpec {
                                bind: "/profile".into(),
                                fields: vec![
                                    text_field("state", "Checked"),
                                    text_field("name", "Printer profile"),
                                    text_field("clearance", "Clearance"),
                                    text_field("printer", "Build volume"),
                                    text_field("filament", "Filament"),
                                ],
                            }),
                        },
                    ],
                },
            }],
            workspaces: Vec::new(),
        }
    }

    fn parse(text: &str) -> Result<Value, PluginError> {
        serde_json::from_str(text).map_err(|e| invalid("reply", e.to_string()))
    }

    fn from_plan(e: PlanError) -> PluginError {
        match e {
            PlanError::Field { field, reason } => invalid(field, reason),
        }
    }

    /// The error with its field's dialog title in the text.
    fn name_field(entry: &str, error: PluginError) -> PluginError {
        match error {
            PluginError::InvalidInput(FieldFailure { field, reason }) => {
                let reason = host::explain(entry, &field, &reason);
                PluginError::InvalidInput(FieldFailure { field, reason })
            }
            other => other,
        }
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: t(&reason.into()),
        })
    }

    export!(Plugin);
}
