#!/usr/bin/env bash
# Every tracked file within the line cap. Exit 0 when all are, 1 naming each
# that is not. Lockfiles, images and the golden files are not counted.
set -euo pipefail

cd "$(dirname "$0")/../.."

cap=1000
over=0
while IFS= read -r -d '' file; do
  case "$file" in
    crates/reef-formats/tests/corpus/* | *.lock | */package-lock.json | *.png | *.jpg | *.svg | *.webp) continue ;;
    *) ;;
  esac
  [[ -f "$file" ]] || continue
  # macOS pads the count with spaces, and the arithmetic drops them.
  lines=$(($(wc -l < "$file")))
  if [[ "$lines" -gt "$cap" ]]; then
    echo "::error file=${file}::${file} has ${lines} lines; the cap is ${cap}"
    over=1
  fi
done < <(git ls-files -z)
exit "$over"
