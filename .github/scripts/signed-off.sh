#!/usr/bin/env bash
# Every new commit ends with its author's `Signed-off-by: Name <address>` line.
# New is what HEAD has and the commit named first has not; with none named,
# that is origin/main. Exit 0 when each has one, 1 naming each that has not.
#
# A merge that holds what git makes of its two parents by itself is passed
# over: nobody wrote anything in it, and GitHub signs off none of those it
# makes. One that holds anything else is somebody's work, and is held to it.
set -euo pipefail

cd "$(dirname "$0")/../.."

# Read before the loop, so that a base git doesn't know fails the check.
commits="$(git rev-list "${1:-origin/main}..HEAD" --)"

# Whether the commit is a merge of two parents that changes nothing itself.
is_plain_merge() {
  local parents merged
  read -ra parents <<<"$(git log -1 --format=%P "$1")"
  (( ${#parents[@]} == 2 )) || return 1
  # It fails where the two are in conflict, which somebody then settled.
  merged="$(git merge-tree --write-tree "${parents[@]}" 2>/dev/null)" || return 1
  [[ "$merged" == "$(git rev-parse "$1^{tree}")" ]]
}

missing=0
while IFS= read -r commit; do
  [[ -n "$commit" ]] || continue
  signer="$(git log -1 --format='%(trailers:key=Signed-off-by,valueonly)' "$commit")"
  if ! grep -Eq '^.+ <[^<> ]+@[^<> ]+>$' <<<"$signer" && ! is_plain_merge "$commit"; then
    echo "::error::$(git log -1 --format='%h %s' "$commit") has no \`Signed-off-by: Name <address>\` line; commit with \`git commit -s\`"
    missing=1
  fi
done <<<"$commits"
exit "$missing"
