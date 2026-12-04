#!/usr/bin/env bash
# Every line of the workspace is run by the suite. Nothing is excluded, and
# every feature is on. Arguments go to cargo llvm-cov, so
# `coverage.sh -p <crate>` measures one crate.
set -euo pipefail

cd "$(dirname "$0")/../.."

if [[ "$#" -eq 0 ]]; then
  set -- --workspace
fi
cargo llvm-cov nextest "$@" --all-features --locked --profile ci --fail-under-lines 100 --show-missing-lines
