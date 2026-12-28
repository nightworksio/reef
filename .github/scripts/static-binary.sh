#!/usr/bin/env bash
# Builds `reef` with the editor that crates/reef-editor/dist holds, linked to
# nothing, into dist/<arch>/ for the image: amd64 or arm64, whichever this
# machine is.
set -euo pipefail

cd "$(dirname "$0")/../.."
case "$(uname -m)" in
  x86_64) target=x86_64-unknown-linux-musl arch=amd64 ;;
  aarch64) target=aarch64-unknown-linux-musl arch=arm64 ;;
  *) echo "binary: no image is made for $(uname -m)" >&2; exit 1 ;;
esac
[[ -s crates/reef-editor/dist/index.html ]] || { echo "binary: build the editor first" >&2; exit 1; }
sudo apt-get update -qq
sudo apt-get install -y -qq musl-tools
rustup target add "$target"
cargo build --locked --release -p reef-cli --target "$target"
built="$(cargo metadata --format-version 1 --no-deps --locked | jq -r .target_directory)/$target/release/reef"
mkdir -p "dist/$arch"
cp "$built" "dist/$arch/reef"
if file "dist/$arch/reef" | grep -q 'dynamically linked'; then
  echo "binary: it is linked to what the image has not" >&2
  exit 1
fi
