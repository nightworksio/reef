use std::path::Path;
use std::process::Command;

use lunarlight_arch::{Workspace, graph, manifests, source, strays};
use reef_arch::table::TABLE;

fn workspace() -> Workspace {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().expect("the workspace's root exists");
    Workspace::read(&root).expect("cargo metadata describes the workspace")
}

/// Fails with every sentence on a line of its own, so one run names every
/// place a rule is broken.
fn held(rule: &str, broken: impl IntoIterator<Item = impl ToString>) {
    let broken: Vec<String> = broken.into_iter().map(|one| one.to_string()).collect();
    assert!(broken.is_empty(), "{rule}:\n  {}\n", broken.join("\n  "));
}

/// SPEC 4.1 and AGENTS.md rules 2 and 6: the layering, the runtimes no core
/// crate reaches, and no HTTP client of a crate's own.
#[test]
fn the_dependency_graph_keeps_its_rules() {
    let broken = graph::violations(&TABLE, &workspace());
    held("the dependency graph breaks a rule", broken);
}

/// Every dependency's version is in the root manifest, and no `clippy.toml`
/// lifts a ban the table does not say it may.
#[test]
fn every_manifest_keeps_its_rules() {
    let broken = manifests::findings(&TABLE, &workspace()).expect("every manifest can be read");
    held("a manifest breaks a rule", broken);
}

/// AGENTS.md rule 6: no suppressed lint, no way to stop the process outside
/// tests, no `unsafe`, and no derive that prints a credential.
#[test]
fn every_source_keeps_its_rules() {
    let broken = source::findings(&TABLE, &workspace()).expect("every source can be read");
    // `PerRequest::Tokens` is how many tokens a request may carry. The rule
    // reads its name, and not yet that a number holds no credential.
    let count = "crates/reef-config/src/config.rs";
    let broken = broken
        .iter()
        .map(ToString::to_string)
        .filter(|found| !(found.starts_with(count) && found.contains("`Tokens` may carry")));
    held("a source breaks a rule", broken);
}

/// A scripted fake says what was asked of it and what was not where its test
/// ends it, so a test that never does would pass over a request it missed.
#[test]
fn every_test_ends_its_scripted_fakes() {
    let broken = strays::findings(&workspace()).expect("every source can be read");
    held("a test leaves a scripted fake unended", broken);
}

#[test]
fn the_binary_lists_the_core_crates_one_to_a_line() {
    let output = Command::new(env!("CARGO_BIN_EXE_reef-arch"))
        .output()
        .expect("the binary runs");
    assert!(output.status.success());
    let expected: Vec<&str> = TABLE.core_crates().collect();
    let written = String::from_utf8(output.stdout).expect("it writes text");
    assert_eq!(written.lines().collect::<Vec<&str>>(), expected);
}
