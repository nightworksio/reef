#!/usr/bin/env bash
# Builds Reef's Worker into deploy/worker/build, as the template there deploys
# it, and starts it in Cloudflare's own runtime, on this machine alone. The
# editor is in it where `just editor` built it first. With `--build` it is built
# and not started.
#
# It needs jq, node, what `npm ci --ignore-scripts` puts in deploy/worker/tests,
# and the wasm-bindgen whose version Cargo.toml pins, which install-tool.sh
# installs. It makes the wasm smaller with wasm-opt where there is one.
set -euo pipefail

cd "$(dirname "$0")/../.."

pinned="$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' Cargo.toml)"
installed="$(wasm-bindgen --version 2>/dev/null | cut -d ' ' -f 2 || true)"
if [[ -z "$pinned" || "$installed" != "$pinned" ]]; then
  echo "worker: wasm-bindgen is ${installed:-not installed}, and Cargo.toml pins ${pinned:-none}" >&2
  exit 1
fi

# Small before fast, as Cloudflare takes a module of no more than so many bytes.
CARGO_PROFILE_RELEASE_OPT_LEVEL=s \
  CARGO_PROFILE_RELEASE_LTO=true \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  CARGO_PROFILE_RELEASE_PANIC=abort \
  cargo build --locked --release -p reef-worker --lib --target wasm32-unknown-unknown
metadata="$(cargo metadata --format-version 1 --locked)"
target="$(jq -r .target_directory <<<"$metadata")"
host="$(jq -r '.packages[] | select(.name == "lunarlight-moth-workers") | .manifest_path' <<<"$metadata")"

build=deploy/worker/build
rm -rf "$build"
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section \
  --out-dir "$build" --out-name app "$target/wasm32-unknown-unknown/release/reef_worker.wasm"
if command -v wasm-opt >/dev/null; then
  # The features Rust's wasm uses, and no other.
  wasm-opt -Os --enable-bulk-memory --enable-mutable-globals --enable-multivalue \
    --enable-nontrapping-float-to-int --enable-reference-types --enable-sign-ext \
    -o "$build/small.wasm" "$build/app_bg.wasm"
  mv "$build/small.wasm" "$build/app_bg.wasm"
else
  echo "worker: no wasm-opt, so the wasm is as large as rustc made it" >&2
fi
# The module the runtime calls, which hands each event to the glue beside it.
cp "$(dirname "$host")/worker.js" "$build/worker.js"
echo "worker: $(($(wc -c < "$build/app_bg.wasm"))) bytes, $(($(gzip -9 -c "$build/app_bg.wasm" | wc -c))) of them compressed"

if [[ "${1:-}" != --build ]]; then
  node .github/scripts/worker.mjs "$build"
fi
