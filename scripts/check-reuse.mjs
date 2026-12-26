#!/usr/bin/env node
// Runs every package test a second time in the same design, and once in a design with many other
// bodies. `solidcraft-cli plugin test` runs each case once in its own small design, so it misses
// fixed feature names that clash on the second use and limits that a large design uses up.
//
// Usage: SOLIDCRAFT_CLI=path/to/solidcraft-cli node scripts/check-reuse.mjs <plugin-folder>

import { execFile } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { availableParallelism, tmpdir } from "node:os";
import { join, resolve } from "node:path";

const BODIES = 300;
const NAME_CLASH = /another feature is called|ambiguous feature/i;
const LIMIT = /fuel|deadline|time limit|memory limit/i;

const root = resolve(process.argv[2] ?? ".");
const cli = process.env.SOLIDCRAFT_CLI || "solidcraft-cli";
const scratch = mkdtempSync(join(tmpdir(), "check-reuse-"));

function cliRun(steps, args = []) {
  return new Promise((done, fail) => {
    // An own settings folder: a case that saves settings must not change the next one.
    const settings = mkdtempSync(join(scratch, "settings-"));
    const env = { ...process.env, SOLIDCRAFT_SETTINGS_DIR: settings };
    const options = { env, maxBuffer: 1 << 28, timeout: 180_000 };
    const child = execFile(cli, ["run", "-", "--results", ...args], options, (error, out, err) => {
      let reply = null;
      try {
        reply = JSON.parse(out);
      } catch {
        // No JSON: the message is on stderr.
      }
      if (!error) return done({ results: reply?.results ?? reply });
      if (error.code === "ENOENT") return fail(new Error(`${cli} was not found`));
      done({ step: reply?.error?.step, error: reply?.error?.error ?? (err.trim() || error.message) });
    });
    child.stdin.on("error", () => {});
    child.stdin.end(JSON.stringify(steps));
  });
}

async function inParallel(items, work) {
  const queue = [...items];
  const worker = async () => {
    for (let item = queue.shift(); item !== undefined; item = queue.shift()) await work(item);
  };
  await Promise.all(Array.from({ length: Math.min(4, availableParallelism()) }, worker));
}

const manifest = JSON.parse(readFileSync(join(root, "plugin.json"), "utf8"));
const effects = new Map(manifest.runtime.entries.map((entry) => [entry.name, entry.effect]));

const inspected = await cliRun([{ command: "plugin.inspect", params: { path: root } }]);
const approval = inspected.results?.[0]?.approval;
if (!approval) throw new Error(`plugin.inspect failed: ${inspected.error}`);

const tests = join(root, "tests");
const cases = readdirSync(tests)
  .filter((name) => name.endsWith(".json"))
  .sort()
  .map((name) => ({ name: name.slice(0, -5), ...JSON.parse(readFileSync(join(tests, name), "utf8")) }))
  .filter((test) => effects.get(test.entry) === "edit" && !test.expect?.error);

const run = (test) => ({
  command: "plugin.run",
  params: { path: root, approval, entry: test.entry, params: test.params ?? {} },
});
const design = (test) => {
  if (!test.design) return [];
  const file = [join(tests, test.design), join(root, test.design)].find((path) => existsSync(path));
  return ["--in", file ?? test.design];
};
// Far from every test part, in rows below and left of the origin.
const others = Array.from({ length: BODIES }, (_, i) => ({
  command: "solid.box",
  params: {
    corner: [-2000 - 20 * (i % 20), -2000 - 20 * Math.floor(i / 20), 0],
    length: 10,
    width: 10,
    height: 10,
    body_name: `Other ${i}`,
  },
}));

const failures = [];
await inParallel(cases, async (test) => {
  const twice = await cliRun([run(test), run(test)], design(test));
  // A second run on the same face or edge may rightly find it changed; a name clash never is right.
  if (twice.error && (NAME_CLASH.test(twice.error) || (!test.design && twice.step === 2))) {
    failures.push(`${test.name}: second use in one design: ${twice.error}`);
  }
});

const seen = new Set();
const firstOfEach = cases.filter((test) => !seen.has(test.entry) && seen.add(test.entry));
await inParallel(firstOfEach, async (test) => {
  const large = await cliRun([...others, run(test)], [...design(test), "--validation", "off"]);
  if (large.error && LIMIT.test(large.error)) {
    failures.push(`${test.name}: design with ${BODIES} other bodies: ${large.error}`);
  }
});

rmSync(scratch, { recursive: true, force: true });
for (const failure of failures) console.error(`FAIL ${failure}`);
console.log(`${manifest.id ?? manifest.name}: ${cases.length} cases twice, ${firstOfEach.length} tools in a large design, ${failures.length} failed`);
process.exitCode = failures.length ? 1 : 0;
