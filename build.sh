#!/usr/bin/env bash
# Builds the component, checks and tests the package and packs fdm-toolkit.zip (without tests).
# Needs: Rust with wasm32-unknown-unknown, wasm-tools, solidcraft-cli (on PATH or in $SOLIDCRAFT_CLI).
set -euo pipefail
cd "$(dirname "$0")"
CLI="${SOLIDCRAFT_CLI:-solidcraft-cli}"
(cd crate && cargo test --quiet && cargo build --release --target wasm32-unknown-unknown)
wasm-tools component new crate/target/wasm32-unknown-unknown/release/fdm_toolkit.wasm -o fdm-toolkit/fdm-toolkit.wasm
"$CLI" plugin check fdm-toolkit
"$CLI" plugin test fdm-toolkit --require-cases
SOLIDCRAFT_CLI="$CLI" node scripts/check-reuse.mjs fdm-toolkit
rm -f fdm-toolkit.zip
(cd fdm-toolkit && zip -rq ../fdm-toolkit.zip plugin.json fdm-toolkit.wasm icons)
echo "done: fdm-toolkit.zip"
