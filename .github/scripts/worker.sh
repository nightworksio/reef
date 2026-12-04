#!/usr/bin/env bash
# Builds reef-server as the module a Worker is deployed with, and checks that a
# Worker can start it: it asks its host for nothing. Herald runs wasm-bindgen
# over its module for the glue its exports need. reef-server has no exports
# yet, so the glue arrives with them, in TODO R5.1.
set -euo pipefail

cd "$(dirname "$0")/../.."

cargo rustc --locked --release -p reef-server --lib --crate-type cdylib --target wasm32-unknown-unknown
module="$(cargo metadata --format-version 1 --no-deps --locked | jq -r .target_directory)/wasm32-unknown-unknown/release/reef_server.wasm"
node .github/scripts/worker.mjs "$module"
echo "worker: $(($(wc -c < "$module"))) bytes"
