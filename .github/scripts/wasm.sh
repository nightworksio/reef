#!/usr/bin/env bash
# Builds every core crate for both wasm32 targets, without a warning. Which
# crates are core is asked of reef-arch, whose table is the one place that says.
set -euo pipefail

cd "$(dirname "$0")/../.."

packages=()
while IFS= read -r name; do
  packages+=(-p "$name")
done < <(cargo run --quiet --locked -p reef-arch)

if [[ "${#packages[@]}" -eq 0 ]]; then
  echo "wasm: reef-arch named no core crate, so nothing would be built" >&2
  exit 1
fi

for target in wasm32-unknown-unknown wasm32-wasip2; do
  echo "wasm: ${target}"
  RUSTFLAGS="-D warnings" cargo build --locked --target "$target" "${packages[@]}"
done
