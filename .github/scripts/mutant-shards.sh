#!/usr/bin/env bash
# The shards cargo-mutants is run in, as the JSON list a workflow's matrix
# takes: one for every 700 mutants, which is at most two hours of them, and
# none where there are no mutants. The arguments are those of `cargo mutants`
# that say which are meant.
set -euo pipefail

cd "$(dirname "$0")/../.."

# Read before it is counted, so that a listing that fails fails this.
mutants="$(cargo mutants --list "$@")"
count="$(grep -c . <<<"$mutants" || true)"
of=$(((count + 699) / 700))

echo "${count} mutants in ${of} shards" >&2
jq -cn --argjson of "$of" '[range($of) | "\(.)/\($of)"]'
