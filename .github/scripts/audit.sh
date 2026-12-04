#!/usr/bin/env bash
# cargo audit over each lockfile given, ignoring the advisories deny.toml
# ignores, so one list holds them for both tools.
set -euo pipefail

cd "$(dirname "$0")/../.."

# Read in a loop rather than with mapfile, which the bash macOS ships lacks,
# and `just audit` runs this on a developer's machine too.
args=(--deny warnings)
while IFS= read -r id; do
  args+=(--ignore "$id")
done < <(grep -o 'RUSTSEC-[0-9]*-[0-9]*' deny.toml || true)
for lockfile in "$@"; do
  cargo audit "${args[@]}" --file "$lockfile"
done
