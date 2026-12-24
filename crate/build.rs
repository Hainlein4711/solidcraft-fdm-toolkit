//! Writes the dialog titles of every entry's fields from plugin.json into `titles.rs`, so an
//! error message names a field the way the dialog does.

use std::{env, fs, path::Path};

use serde_json::Value;

const MANIFEST: &str = "../fdm-toolkit/plugin.json";

fn main() {
    println!("cargo:rerun-if-changed={MANIFEST}");
    println!("cargo:rerun-if-changed=build.rs");
    let text = fs::read_to_string(MANIFEST).expect("read plugin.json");
    let manifest: Value = serde_json::from_str(&text).expect("parse plugin.json");
    let entries = manifest.pointer("/runtime/entries").and_then(Value::as_array);
    let mut rows = String::new();
    for entry in entries.into_iter().flatten() {
        let name = entry["name"].as_str().expect("entry name");
        let fields = entry.pointer("/input_schema/properties").and_then(Value::as_object);
        for (key, schema) in fields.into_iter().flatten() {
            let shared = schema["$ref"]
                .as_str()
                .and_then(|path| manifest.pointer(path.trim_start_matches('#')));
            let title = schema["title"].as_str().or_else(|| shared?["title"].as_str());
            if let Some(title) = title {
                rows.push_str(&format!("    ({name:?}, {key:?}, {title:?}),\n"));
            }
        }
    }
    let code = format!("pub const TITLES: &[(&str, &str, &str)] = &[\n{rows}];\n");
    let out = env::var("OUT_DIR").expect("OUT_DIR");
    fs::write(Path::new(&out).join("titles.rs"), code).expect("write titles.rs");
}
