#!/usr/bin/env node
// Checks the README and the current release notes against the plugin as it is built.
// One direction only: what the documentation claims must exist in plugin.json, the Workshop
// listing or the repository. It does not ask whether every feature is documented.
//
// Run from the repository root: node scripts/check-docs.mjs
// Exits 1 and lists every problem when a claim does not hold.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const problems = [];
const fail = (where, what) => problems.push(`${where}: ${what}`);

const listing = JSON.parse(readFileSync(join(root, "solidcraft-workshop.json"), "utf8"));
const id = listing.id;
const manifestPath = join(root, id, "plugin.json");
if (!existsSync(manifestPath)) {
  console.error(`check-docs: no ${id}/plugin.json (the listing's id names the package folder)`);
  process.exit(1);
}
const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
const entries = new Map(manifest.runtime.entries.map((e) => [e.name, e]));
const groups = new Set((manifest.runtime.ribbon_groups ?? []).map((g) => g.label.trim()));

// Every text the app shows for this plugin: entry titles, ribbon and menu labels, group labels,
// panel buttons, columns and form fields, field titles and choice titles.
const uiTexts = new Set([manifest.name]);
for (const e of manifest.runtime.entries) {
  const schema = e.input_schema ?? {};
  if (schema.title) uiTexts.add(schema.title);
  if (e.label) uiTexts.add(e.label);
  for (const s of e.slots ?? []) {
    if (s.label) uiTexts.add(s.label);
    if (s.name) uiTexts.add(s.name);
  }
  for (const p of Object.values(schema.properties ?? {})) {
    if (p.title) uiTexts.add(p.title);
    for (const c of p.oneOf ?? []) if (c.title) uiTexts.add(c.title);
  }
}
for (const g of groups) uiTexts.add(g);
const walk = (v) => {
  if (Array.isArray(v)) return v.forEach(walk);
  if (v && typeof v === "object") {
    for (const k of ["label", "title"]) if (typeof v[k] === "string") uiTexts.add(v[k]);
    Object.values(v).forEach(walk);
  }
};
walk(manifest.runtime.ui ?? {});

// Versions: the manifest, the crate, the listing, its package and the release notes agree.
const version = manifest.version;
const cargo = readFileSync(join(root, "crate", "Cargo.toml"), "utf8").match(/^version\s*=\s*"([^"]+)"/m)?.[1];
if (cargo !== version) fail("crate/Cargo.toml", `version ${cargo}, plugin.json says ${version}`);
if (listing.version !== version) fail("solidcraft-workshop.json", `version ${listing.version}, plugin.json says ${version}`);
const pkg = listing.files.find((f) => f.role === "package")?.asset;
if (pkg !== `${id}-${version}.zip`) fail("solidcraft-workshop.json", `package ${pkg}, expected ${id}-${version}.zip`);
const notesPath = join("release-notes", `v${version}.md`);
if (!existsSync(join(root, notesPath))) fail(notesPath, "missing for the current version");
for (const f of listing.files) {
  if (f.path && !existsSync(join(root, f.path))) fail("solidcraft-workshop.json", `lists ${f.path}, which does not exist`);
}

function checkMarkdown(file) {
  const text = readFileSync(join(root, file), "utf8").replace(/\r\n/g, "\n");
  const lines = text.split("\n");

  const fences = lines.filter((l) => l.trimStart().startsWith("```")).length;
  if (fences % 2) fail(file, "unbalanced code fence");

  // `id.entry` names an entry of this plugin, except a file name such as `id.zip` and an
  // entry the same line says was removed.
  for (const line of lines) {
    if (/\b(former|is gone|was removed|removed in)\b/i.test(line)) continue;
    for (const [, entry] of line.matchAll(new RegExp("`" + id.replace(/[-.]/g, "\\$&") + "\\.([a-z0-9-]+)`", "g"))) {
      if (/^(zip|wasm|json|md)$/.test(entry)) continue;
      if (!entries.has(entry)) fail(file, `\`${id}.${entry}\` is not an entry`);
    }
  }

  // Pictures the text shows exist.
  for (const [, src] of text.matchAll(/!\[[^\]]*\]\(([^)\s]+)\)/g)) {
    if (!/^https?:/.test(src) && !existsSync(join(root, src))) fail(file, `picture ${src} does not exist`);
  }

  // A bold name followed by "drop-down" is a ribbon group.
  for (const [, label] of text.matchAll(/\*\*([^*]+)\*\*\s+drop-down/g)) {
    if (!groups.has(label.trim())) fail(file, `"${label}" is called a drop-down but is no ribbon group`);
  }

  // Tables: a column headed "Tool" or "Tools" holds entry names; a column headed
  // "Ribbon group" holds group labels (or an entry's own button).
  let header = null;
  for (const line of lines) {
    if (!line.trim().startsWith("|")) {
      header = null;
      continue;
    }
    const cells = line.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
    if (!header) {
      header = cells.map((c) => c.toLowerCase());
      continue;
    }
    if (cells.every((c) => /^:?-+:?$/.test(c))) continue;
    cells.forEach((cell, i) => {
      const head = header[i] ?? "";
      if (head === "tool" || head === "tools") {
        for (const [, token] of cell.matchAll(/`([^`]+)`/g)) {
          const name = token.startsWith(`${id}.`) ? token.slice(id.length + 1) : token;
          // Only bare names are entry claims; values in brackets such as `M3` are not.
          if (/^[a-z][a-z0-9-]*$/.test(name) && !cell.slice(0, cell.indexOf(token)).includes("(")) {
            if (!entries.has(name)) fail(file, `table "${head}" lists \`${token}\`, which is not an entry`);
          }
        }
      }
      if (head === "ribbon group") {
        const label = cell.match(/\*\*([^*]+)\*\*/)?.[1]?.trim();
        if (label && !groups.has(label) && !uiTexts.has(label)) fail(file, `ribbon group "${label}" does not exist`);
      }
      // A column headed "In the <group> drop-down" holds menu rows of that ribbon group.
      if (head.startsWith("in the ") && head.endsWith(" drop-down")) {
        const name = head.slice("in the ".length, -" drop-down".length);
        if (![...groups].some((g) => g.toLowerCase() === name)) fail(file, `column "${head}" names no ribbon group`);
        const label = cell.match(/\*\*([^*]+)\*\*/)?.[1]?.trim();
        if (label && !uiTexts.has(label)) fail(file, `menu row "${label}" is not a title or label of this plugin`);
      }
    });
  }

  // Bold text in a sentence about a button, a panel or a dialog names something the app shows.
  // Not checked: the bold lead of a list item or paragraph that ends in a colon or a comma (a
  // heading such as "- **Tidier ribbon**:", not a control), and bold text holding a link or code.
  // A bold lead that starts a sentence ("**Fix selected** runs …") is checked like any other.
  for (const line of lines) {
    if (!/\b(button|dialog|drop-down)\b|\bpanel['’]s\b|\bthe panel\b/i.test(line)) continue;
    const lead = line.match(/^\s*(?:[-*>]\s+)?\*\*([^*]+)\*\*(?=\s*[:,])/)?.[1] ?? line.match(/^\s*(?:[-*>]\s+)?\*\*([^*]+:)\*\*/)?.[1];
    for (const [, label] of line.matchAll(/\*\*([^*]+)\*\*/g)) {
      const l = label.trim();
      if (label === lead || /[[`]/.test(l)) continue;
      if (uiTexts.has(l) || groups.has(l)) continue;
      if (/^(Preferences|File|Model|Plugins)\b|›/.test(l)) continue; // the app's own menus
      fail(file, `"${l}" is named as a control, but plugin.json shows no such text`);
    }
  }
}

// The README states the oldest SolidCraft the listing allows, in the words users look for.
const minApp = listing.min_app_version;
if (minApp && !readFileSync(join(root, "README.md"), "utf8").includes(`SolidCraft ${minApp} or newer`)) {
  fail("README.md", `does not say "Requires SolidCraft ${minApp} or newer" (min_app_version in solidcraft-workshop.json)`);
}

checkMarkdown("README.md");
if (existsSync(join(root, notesPath))) checkMarkdown(notesPath);

if (problems.length) {
  console.error(`check-docs: ${problems.length} problem(s)`);
  for (const p of problems) console.error(`  ${p}`);
  process.exit(1);
}
console.log(`check-docs: README.md and ${notesPath} match ${id} ${version}`);
