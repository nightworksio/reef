#!/usr/bin/env bash
# Builds the editor into crates/reef-editor/dist, which reef-cli embeds as it
# is built next: the page, its sheet, its mark, the script that starts it, the
# glue wasm-bindgen writes and the wasm. Each but the page is named by a hash
# of its content, so that a browser keeps it for good (reef_server::pages).
#
# It needs the wasm-bindgen whose version Cargo.toml pins, which
# install-tool.sh installs, and makes the wasm smaller with wasm-opt where
# there is one.
set -euo pipefail

cd "$(dirname "$0")/../.."

pinned="$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' Cargo.toml)"
installed="$(wasm-bindgen --version 2>/dev/null | cut -d ' ' -f 2 || true)"
if [[ -z "$pinned" || "$installed" != "$pinned" ]]; then
  echo "editor: wasm-bindgen is ${installed:-not installed}, and Cargo.toml pins ${pinned:-none}" >&2
  echo "editor: cargo install wasm-bindgen-cli --version ${pinned} --locked" >&2
  exit 1
fi

# Small before fast, as it is read over a network: set here and not in a
# profile of the workspace, whose binary is made to be fast.
CARGO_PROFILE_RELEASE_OPT_LEVEL=s \
  CARGO_PROFILE_RELEASE_LTO=true \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  CARGO_PROFILE_RELEASE_PANIC=abort \
  cargo build --locked --release -p reef-editor --bin reef-editor --target wasm32-unknown-unknown
target="$(cargo metadata --format-version 1 --no-deps --locked | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"

made="$(mktemp -d)"
trap 'rm -rf "$made"' EXIT
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section \
  --out-dir "$made" --out-name glue "$target/wasm32-unknown-unknown/release/reef-editor.wasm"
if command -v wasm-opt >/dev/null; then
  # The features Rust's wasm uses, and no other.
  wasm-opt -Os --enable-bulk-memory --enable-mutable-globals --enable-multivalue \
    --enable-nontrapping-float-to-int --enable-reference-types --enable-sign-ext \
    -o "$made/small.wasm" "$made/glue_bg.wasm"
  mv "$made/small.wasm" "$made/glue_bg.wasm"
else
  echo "editor: no wasm-opt, so the wasm is as large as rustc made it" >&2
fi

web=crates/reef-editor/web
mkdir "$made/dist"

digest() {
  local file="$1"
  if command -v sha256sum >/dev/null; then sha256sum "$file"; else shasum -a 256 "$file"; fi | cut -c 1-16
}

# hashed <file> <name> <kind>: puts the file into dist by the hash of its
# content, and says the name it has there.
hashed() {
  local file="$1" stem="$2" kind="$3" name
  name="${stem}-$(digest "$file").${kind}"
  cp "$file" "$made/dist/$name"
  echo "$name"
}

# What each file asks for is named in it before it is hashed itself.
wasm="$(hashed "$made/glue_bg.wasm" editor wasm)"
glue="$(hashed "$made/glue.js" editor js)"
sed -e "s/editor\.js/${glue}/" -e "s/editor\.wasm/${wasm}/" "$web/start.js" > "$made/start.js"
start="$(hashed "$made/start.js" start js)"
sheet="$(hashed "$web/editor.css" editor css)"
mark="$(hashed "$web/mark.svg" mark svg)"
sed -e "s/assets\/start\.js/assets\/${start}/" -e "s/assets\/editor\.css/assets\/${sheet}/" \
  -e "s/assets\/mark\.svg/assets\/${mark}/" "$web/index.html" > "$made/dist/index.html"

# What was built before goes, and the directory stays, with the file that
# keeps it.
dist=crates/reef-editor/dist
find "$dist" -mindepth 1 ! -name .gitignore -delete
cp "$made/dist/"* "$dist/"
echo "editor: $(($(wc -c < "$dist/$wasm"))) bytes of wasm in ${dist}"
