#!/usr/bin/env bash
# Builds reef from the Action's own checkout. Reef names each Lunarlight
# component as a path dependency on ../lunarlight, so:
#
# - `source` clones Lunarlight there at LUNARLIGHT_REF, where no checkout is
#   there already, as in reef's own CI, and writes the step's `key` output:
#   the exact sources of both, the toolchain and the runner, which the
#   build's cache is restored by and never by a prefix.
# - `build` removes what the cache holds of the two repositories' own
#   crates, so that they compile from these sources and only the
#   dependencies' build comes from the cache, and builds the binary, whose
#   path is the step's `binary` output.
set -euo pipefail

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
    if [[ ! -e "$lunarlight/Cargo.toml" ]]; then
      url="${LUNARLIGHT_URL:-https://github.com/nightworksio/lunarlight.git}"
      git clone --quiet --depth 1 --branch "${LUNARLIGHT_REF:-main}" -- "$url" "$lunarlight"
    fi
    commit=$(git -C "$lunarlight" rev-parse HEAD)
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
  *)
    echo "::error::build.sh takes source or build"
    exit 1
    ;;
esac
