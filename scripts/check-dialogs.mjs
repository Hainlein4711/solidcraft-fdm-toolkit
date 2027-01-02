#!/usr/bin/env node
// Checks that SolidCraft can draw a dialog for every command entry of a plugin: each field may use
// only the JSON-schema keys the app's form accepts (crates/ui-egui/src/plugin_menu.rs, fn form,
// field and selection_field, SolidCraft 0.68). A field with any other key makes the app show
// "This entry needs to be run from the agent or CLI." instead of the form.
//
// Usage: node check-dialogs.mjs <package folder with plugin.json> [...]
import { readFileSync } from "node:fs";
import { join } from "node:path";

const ANNOTATIONS = [
  "type", "title", "description", "default", "unit", "x-unit", "units", "examples", "$comment", "deprecated",
  "x-solidcraft-visible-when", "x-solidcraft-enabled-when", "x-solidcraft-defaults", "x-solidcraft-grant",
  "x-solidcraft-section", "x-solidcraft-unit-from", "x-solidcraft-help",
];
const SELECTION = [
  "type", "title", "description", "minItems", "maxItems", "items", "$comment", "deprecated",
  "x-solidcraft-selection", "x-solidcraft-visible-when", "x-solidcraft-enabled-when",
  "x-solidcraft-section", "x-solidcraft-help",
];
const ALLOWED = {
  "number": ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf"],
  "integer": ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"],
  "boolean": [],
  "string-choice": ["enum", "oneOf", "minLength", "maxLength", "format"],
  "string": ["minLength", "maxLength", "format", "x-solidcraft-font", "x-solidcraft-choices"],
};

// SolidCraft inlines `{"$ref": "#/$defs/name"}` from the entry's own or the manifest's `$defs`
// when it loads the manifest; keys beside the `$ref` override the definition's
// (crates/craft-plugin/src/schema_refs.rs).
function resolve(schema, manifest, depth = 0) {
  if (Array.isArray(schema)) return schema.map((s) => resolve(s, manifest, depth));
  if (!schema || typeof schema !== "object") return schema;
  let out = {};
  const ref = typeof schema.$ref === "string" ? schema.$ref.match(/^#\/\$defs\/(.+)$/) : null;
  if (ref && depth < 16) {
    const def = manifest.$defs?.[ref[1]];
    if (def) out = { ...resolve(def, manifest, depth + 1) };
  }
  for (const [k, v] of Object.entries(schema)) {
    if (ref && k === "$ref") continue;
    if (k === "$defs") continue;
    out[k] = resolve(v, manifest, depth);
  }
  return out;
}

function fieldProblem(key, p) {
  if (!p || typeof p !== "object") return "not an object";
  const kind = p.type;
  if (kind === "array") {
    const bad = Object.keys(p).filter((k) => !SELECTION.includes(k));
    if (bad.length) return `selection field with unsupported key(s) ${bad.join(", ")}`;
    // `bodies` and `body_ids` send names, the annotation sends references: together every pick is refused.
    if ("x-solidcraft-selection" in p && ["bodies", "body_ids"].includes(key)) {
      return `SolidCraft refuses every pick in ${key} with x-solidcraft-selection: leave the annotation out`;
    }
    if (!("x-solidcraft-selection" in p) && !["bodies", "body_ids", "selection", "target", "targets"].includes(key)) {
      return "list field without x-solidcraft-selection";
    }
    if (p.items && (Object.keys(p.items).length !== 1 || !["string", "object"].includes(p.items.type))) return "items may only give its type";
    return null;
  }
  if (typeof kind !== "string") return "no type";
  const choice = "enum" in p || "oneOf" in p;
  let allowed;
  if (kind === "string" && choice) {
    if (("enum" in p) === ("oneOf" in p)) return "string with both or neither of enum and oneOf";
    allowed = ALLOWED["string-choice"];
  } else if (!choice && ALLOWED[kind]) {
    allowed = ALLOWED[kind];
  } else {
    return `type ${kind}${choice ? " with choices" : ""} is not drawn`;
  }
  const bad = Object.keys(p).filter((k) => !ANNOTATIONS.includes(k) && !allowed.includes(k));
  if (bad.length) return `unsupported key(s) ${bad.join(", ")}`;
  if ("multipleOf" in p && !(p.multipleOf > 0)) return "multipleOf must be > 0";
  if (typeof p.minimum === "number" && typeof p.maximum === "number" && p.minimum > p.maximum) return "minimum > maximum";
  return null;
}

let problems = 0;
for (const dir of process.argv.slice(2)) {
  const m = JSON.parse(readFileSync(join(dir, "plugin.json"), "utf8"));
  for (const e of m.runtime.entries ?? []) {
    if (e.kind && e.kind !== "command") continue; // importers and exporters use the file dialogs
    // A listener's entry has no dialog: the app only calls it.
    if ((m.runtime.listeners ?? []).some((l) => l.entry === e.name) && !(e.slots ?? []).length) continue;
    const defs = { ...(m.$defs ?? {}), ...(e.input_schema?.$defs ?? {}) };
    const s = resolve(e.input_schema ?? {}, { $defs: defs });
    const where = `${m.id}.${e.name}`;
    if (s.type && s.type !== "object") { console.log(`${where}: root type ${s.type}`); problems++; continue; }
    const rootBad = ["$ref", "oneOf", "anyOf", "allOf", "if", "not"].filter((k) => k in s);
    if (rootBad.length) { console.log(`${where}: root ${rootBad.join(", ")}`); problems++; continue; }
    const props = s.properties ?? {};
    for (const r of s.required ?? []) if (!(r in props)) { console.log(`${where}: required ${r} has no field`); problems++; }
    for (const [key, p] of Object.entries(props)) {
      const why = fieldProblem(key, p);
      if (why) { console.log(`${where}: field ${key}: ${why}`); problems++; }
    }
  }
}
console.log(problems ? `${problems} dialog problem(s)` : "every command entry's dialog can be drawn");
process.exit(problems ? 1 : 0);
