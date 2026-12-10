#!/usr/bin/env bash
# Every new commit ends with its author's `Signed-off-by: Name <address>` line.
# New is what HEAD has and the commit named first has not; with none named,
# that is origin/main. Exit 0 when each has one, 1 naming each that has not.
set -euo pipefail

cd "$(dirname "$0")/../.."

# Read before the loop, so that a base git doesn't know fails the check.
commits="$(git rev-list "${1:-origin/main}..HEAD" --)"

missing=0
while IFS= read -r commit; do
  [[ -n "$commit" ]] || continue
  signer="$(git log -1 --format='%(trailers:key=Signed-off-by,valueonly)' "$commit")"
  if ! grep -Eq '^.+ <[^<> ]+@[^<> ]+>$' <<<"$signer"; then
    echo "::error::$(git log -1 --format='%h %s' "$commit") has no \`Signed-off-by: Name <address>\` line; commit with \`git commit -s\`"
    missing=1
  fi
done <<<"$commits"
exit "$missing"
