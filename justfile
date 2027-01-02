# Reef's tasks. `just` lists them.
default:
    @just --list

# Everything that must pass before a pull request, stopping at the first failure.
ci: fmt clippy test coverage msrv wasm worker deny audit typos links markdown lines secrets signed-off scripts workflows

# Formatting, checked and not rewritten.
fmt:
    cargo fmt --all --check

# Clippy, pedantic, with every warning an error.
clippy:
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

# The suite. nextest runs no doctest, so cargo test runs those beside it.
test:
    cargo nextest run --workspace --all-features --locked --profile ci
    cargo test --doc --workspace --all-features --locked

# Every line is run by the suite. `just coverage -p reef-model` measures one crate.
coverage *ARGS:
    .github/scripts/coverage.sh {{ARGS}}

# The suite on the oldest toolchain, `rust-version` in Cargo.toml.
msrv:
    #!/usr/bin/env bash
    set -euo pipefail
    declared="$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' Cargo.toml)"
    echo "msrv: ${declared}"
    RUSTUP_TOOLCHAIN="${declared}" cargo test --workspace --all-features --locked --target-dir target/msrv

# Every core crate, built for wasm32-unknown-unknown and wasm32-wasip2.
wasm:
    .github/scripts/wasm.sh

# Reef's Worker, built into deploy/worker/build as it is deployed, and started in
# Cloudflare's runtime on this machine. Needs jq, node, wasm-bindgen at the
# version Cargo.toml pins, and `npm ci --ignore-scripts` in deploy/worker/tests.
# `just worker --build` starts nothing.
worker *ARGS:
    .github/scripts/worker.sh {{ARGS}}

# The editor's page, built into crates/reef-editor/dist, which `reef` embeds as
# it is built next. Needs wasm-bindgen at the version Cargo.toml pins.
editor:
    .github/scripts/editor.sh

# The editor in a browser, against the binary built with it. Needs node, and
# the browser `node_modules/.bin/playwright install --only-shell chromium` puts
# there.
editor-test: editor
    cargo clippy -p reef-editor --target wasm32-unknown-unknown --locked -- -D warnings
    cargo build --locked -p reef-cli
    cd crates/reef-editor/e2e && npm ci --ignore-scripts && npm test

# The editor in a browser, against the Worker built with it, in Cloudflare's
# runtime on this machine. Needs what `worker` and `editor-test` need.
worker-browser: editor (worker "--build")
    cd crates/reef-editor/e2e && npm ci --ignore-scripts && npm run worker

# Licences, advisories, bans and sources of every dependency.
deny:
    cargo deny --locked check

# The advisories a second time, by cargo audit.
audit:
    .github/scripts/audit.sh Cargo.lock

# Spelling.
typos:
    typos

# Every link in the Markdown. It asks the network.
links:
    lychee --no-progress --config lychee.toml .

# The Markdown, dot-directories included.
markdown:
    markdownlint-cli2 '**/*.md' '!target/**' '!.claude/**' '!.planning/**' '!**/node_modules/**' '!crates/reef-formats/tests/corpus/**'

# No tracked file is longer than 1000 lines.
lines:
    .github/scripts/line-cap.sh

# No secret in any commit.
secrets:
    gitleaks git --no-banner --redact --exit-code 1 .

# Every commit main has not ends with its author's sign-off.
signed-off:
    .github/scripts/signed-off.sh

# The scripts and the Action's, and the tests of those that decide something.
scripts:
    shellcheck .github/scripts/*.sh .github/action/*.sh
    python3 -m unittest discover .github/scripts

# The workflows.
workflows:
    actionlint
    zizmor --offline .

# Not part of `ci`: it reads files outside this repository.

# The golden tests, also on the catalogs of the project in DIRECTORY, read
# where they are and never copied: `just corpus ../app`.
corpus DIRECTORY:
    #!/usr/bin/env bash
    set -euo pipefail
    REEF_CORPUS="$(cd "{{DIRECTORY}}" && pwd)"
    export REEF_CORPUS
    echo "corpus: ${REEF_CORPUS}"
    cargo nextest run -p reef-formats --release --locked --run-ignored all --no-fail-fast --success-output final

# A scan of the project in DIRECTORY, read where it is: what it uses, what is
# dynamic, and what its catalogs have that no code uses. It is set up as
# `reef init` would, or by the reef.toml at CONFIG, kept outside the project:
# `just scan ../app` or `just scan ../app /tmp/reef.toml`.
scan DIRECTORY CONFIG="":
    #!/usr/bin/env bash
    set -euo pipefail
    REEF_SCAN="$(cd "{{DIRECTORY}}" && pwd)"
    export REEF_SCAN
    if [ -n "{{CONFIG}}" ]; then
        REEF_SCAN_CONFIG="$(cd "$(dirname "{{CONFIG}}")" && pwd)/$(basename "{{CONFIG}}")"
        export REEF_SCAN_CONFIG
    fi
    echo "scan: ${REEF_SCAN}"
    cargo nextest run -p reef-scan --release --locked --run-ignored only --no-fail-fast --success-output final a_whole_project

# Not part of `ci`, which runs the same tests with few rounds and one seed.

# Every reader and scanner over damaged files for MINUTES, each run by another
# seed, until one fails.
fuzz MINUTES="60" *ROUNDS:
    .github/scripts/fuzz.sh {{MINUTES}} {{ROUNDS}}

# Not part of `ci`: it takes longer than everything else together.

# Every mutant of the workspace, or of one crate, noticed by a test. The copy
# cargo-mutants builds is made beside this checkout, where its
# `../lunarlight` is the Lunarlight beside Reef.
mutants *ARGS:
    TMPDIR="{{parent_directory(justfile_directory())}}" cargo mutants --no-shuffle {{ARGS}}
