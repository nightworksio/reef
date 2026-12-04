#!/usr/bin/env bash
# Every commit ends with its author's `Signed-off-by: Name <address>` line.
# Exit 0 when each has one, 1 naming each that has not.
set -euo pipefail

cd "$(dirname "$0")/../.."

missing=0
while IFS= read -r commit; do
  signer="$(git log -1 --format='%(trailers:key=Signed-off-by,valueonly)' "$commit")"
  if ! grep -Eq '^.+ <[^<> ]+@[^<> ]+>$' <<<"$signer"; then
    echo "::error::$(git log -1 --format='%h %s' "$commit") has no \`Signed-off-by: Name <address>\` line; commit with \`git commit -s\`"
    missing=1
  fi
done < <(git rev-list HEAD)
exit "$missing"
