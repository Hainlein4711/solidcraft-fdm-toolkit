#!/usr/bin/env bash
# Baut die Komponente, prüft und testet das Paket und packt fdm-toolkit.zip (ohne Tests).
# Braucht: Rust mit wasm32-unknown-unknown, wasm-tools, solidcraft-cli (im PATH oder $SOLIDCRAFT_CLI).
set -euo pipefail
cd "$(dirname "$0")"
CLI="${SOLIDCRAFT_CLI:-solidcraft-cli}"
(cd crate && cargo test --quiet && cargo build --release --target wasm32-unknown-unknown)
wasm-tools component new crate/target/wasm32-unknown-unknown/release/fdm_toolkit.wasm -o fdm-toolkit/fdm-toolkit.wasm
"$CLI" plugin check fdm-toolkit
"$CLI" plugin test fdm-toolkit --require-cases
rm -f fdm-toolkit.zip
(cd fdm-toolkit && zip -q ../fdm-toolkit.zip plugin.json fdm-toolkit.wasm)
echo "fertig: fdm-toolkit.zip"
