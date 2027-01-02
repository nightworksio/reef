#!/usr/bin/env bash
# fuzz.sh [MINUTES] [ROUNDS]: every fuzz test, over damaged copies of the golden
# files, again and again with another seed until the time is up. It ends at the
# first failure, which names the seed that finds it again:
#
#   REEF_FUZZ_SEED=<seed> REEF_FUZZ_ROUNDS=<rounds> just fuzz 0
#
# More rounds than these take the largest formats past nextest's time for a test.
# A run that began is finished, so it takes a little longer than it is told.
set -euo pipefail

minutes="${1:-60}"
rounds="${2:-${REEF_FUZZ_ROUNDS:-500}}"
for number in "$minutes" "$rounds"; do
  if [[ ! "$number" =~ ^[0-9]+$ ]]; then
    echo "usage: fuzz.sh [MINUTES] [ROUNDS]" >&2
    exit 2
  fi
done

tests=(-p reef-formats -p reef-scan --release --locked)
# Built before the clock starts.
cargo nextest run "${tests[@]}" --no-run
fuzz=(cargo nextest run "${tests[@]}" --no-fail-fast --status-level fail)
fuzz+=(--final-status-level fail -E 'test(fuzz::) | test(scramble::)')

until_second=$((SECONDS + minutes * 60))
runs=0
while :; do
  # 62 random bits, which a `u64` holds and which are never none.
  seed="${REEF_FUZZ_SEED:-$(((RANDOM << 47 | RANDOM << 32 | RANDOM << 17 | RANDOM << 2) + 1))}"
  if ! REEF_FUZZ_SEED="$seed" REEF_FUZZ_ROUNDS="$rounds" "${fuzz[@]}"; then
    echo "fuzz: found by REEF_FUZZ_SEED=$seed REEF_FUZZ_ROUNDS=$rounds" >&2
    exit 1
  fi
  runs=$((runs + 1))
  if ((SECONDS >= until_second)); then break; fi
done
echo "fuzz: $runs runs of $rounds rounds, and nothing found"
