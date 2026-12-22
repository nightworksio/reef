#!/usr/bin/env bash
# Builds reef from the Action's own checkout. Reef names each Lunarlight
# component as a path dependency on ../lunarlight, so:
#
# - `source` puts Lunarlight there at one commit: LUNARLIGHT_REF where it is
#   given, and else the one lunarlight.sha beside this script pins. It is
#   fetched by its SHA alone, never by a branch that moves, and checked
#   against it; a checkout already there, as in reef's own CI, is moved to
#   it. Then it writes the step's `key` output: the exact sources of both,
#   the toolchain and the runner, which the build's cache is restored by and
#   never by a prefix.
# - `build` removes what the cache holds of the two repositories' own
#   crates, so that they compile from these sources and only the
#   dependencies' build comes from the cache, and builds the binary, whose
#   path is the step's `binary` output.
set -euo pipefail

fail() {
  echo "::error::$1"
  exit 1
}

mode="${1:-}"
here="${GITHUB_ACTION_PATH:?GITHUB_ACTION_PATH is the checkout of the Action}"
lunarlight="$here/../lunarlight"

if command -v sha256sum > /dev/null; then
  sum=(sha256sum)
else
  sum=(shasum --algorithm 256)
fi

case "$mode" in
  source)
    pinned=$(tr -d '[:space:]' < "$here/.github/action/lunarlight.sha")
    want="${LUNARLIGHT_REF:-$pinned}"
    if [[ ! "$want" =~ ^[0-9a-f]{40}$ ]]; then
      fail "Lunarlight is taken at a commit's full SHA, and $want is none"
    fi
    if [[ ! -e "$lunarlight" ]]; then
      git init --quiet "$lunarlight"
    fi
    if [[ ! -e "$lunarlight/.git" ]]; then
      fail "$lunarlight is there, and is no git checkout to put Lunarlight in"
    fi
    if [[ "$(git -C "$lunarlight" rev-parse --verify --quiet HEAD || true)" != "$want" ]]; then
      url="${LUNARLIGHT_URL:-https://github.com/nightworksio/lunarlight.git}"
      git -C "$lunarlight" fetch --quiet --depth 1 -- "$url" "$want"
      git -C "$lunarlight" checkout --quiet --detach FETCH_HEAD
    fi
    commit=$(git -C "$lunarlight" rev-parse HEAD)
    if [[ "$commit" != "$want" ]]; then
      fail "Lunarlight was fetched at $commit, and not at $want"
    fi
    cd "$here"
    tree=$(find Cargo.toml Cargo.lock rust-toolchain.toml crates -type f | LC_ALL=C sort \
      | xargs "${sum[@]}" | "${sum[@]}" | cut -d ' ' -f 1)
    echo "Reef builds against Lunarlight at $commit."
    echo "key=reef-build-${RUNNER_OS:-}-${RUNNER_ARCH:-}-$tree-$commit" >> "$GITHUB_OUTPUT"
    ;;
  build)
    cd "$here"
    # Every package without a registry is one of the two repositories'.
    packages=()
    while IFS= read -r package; do
      packages+=("$package")
    done < <(cargo metadata --locked --format-version 1 \
      | jq -r '.packages[] | select(.source == null) | "--package=" + .name')
    cargo clean --locked --release "${packages[@]}"
    cargo build --locked --release --package reef-cli
    echo "binary=$PWD/target/release/reef" >> "$GITHUB_OUTPUT"
    ;;
  *) fail "build.sh takes source or build" ;;
esac
