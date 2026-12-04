use std::path::Path;
use std::process::Command;

use reef_arch::{Workspace, graph, source, table};

fn workspace() -> Workspace {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().expect("the workspace's root exists");
    Workspace::read(&root).expect("cargo metadata describes the workspace")
}

/// Fails with every sentence on a line of its own, so one run names every
/// place a rule is broken.
fn held(rule: &str, broken: &[String]) {
    assert!(broken.is_empty(), "{rule}:\n  {}\n", broken.join("\n  "));
}

/// SPEC 4.1 and AGENTS.md rules 2 and 6: the layering, the runtimes no core
/// crate reaches, and no HTTP client of a crate's own.
#[test]
fn the_dependency_graph_keeps_its_rules() {
    let broken: Vec<String> = graph::violations(&workspace())
        .iter()
        .map(ToString::to_string)
        .collect();
    held("the dependency graph breaks a rule", &broken);
}

/// AGENTS.md rule 6: no suppressed lint, no way to stop the process outside
/// tests, no `unsafe`, and no derive that prints a credential.
#[test]
fn every_source_keeps_its_rules() {
    let broken: Vec<String> = source::findings(&workspace())
        .expect("every source can be read")
        .iter()
        .map(ToString::to_string)
        .collect();
    held("a source breaks a rule", &broken);
}

#[test]
fn the_binary_lists_the_core_crates_one_to_a_line() {
    let output = Command::new(env!("CARGO_BIN_EXE_reef-arch"))
        .output()
        .expect("the binary runs");
    assert!(output.status.success());
    let expected: Vec<&str> = table::core_crates().collect();
    let written = String::from_utf8(output.stdout).expect("it writes text");
    assert_eq!(written.lines().collect::<Vec<&str>>(), expected);
}

#[test]
fn the_workspace_is_read_with_its_sources() {
    let workspace = workspace();
    let arch = workspace
        .packages
        .iter()
        .find(|package| package.name == "reef-arch")
        .expect("this crate is a member");
    assert_eq!(arch.roots.len(), 2, "a library and a binary");
    assert!(arch.reaches.contains_key("cargo_metadata"));
    assert_eq!(workspace.label(&arch.directory), "crates/reef-arch");
}
