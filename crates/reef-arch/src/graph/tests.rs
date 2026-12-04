use super::*;
use crate::workspace::{Dependency, Package};

/// The real table's crates, with no edge between them.
fn placed() -> Workspace {
    Workspace {
        root: "/workspace".into(),
        packages: table::CRATES
            .iter()
            .map(|row| Package {
                name: row.name.to_owned(),
                own_clippy_config: row.own_clippy,
                ..Package::default()
            })
            .collect(),
    }
}

/// The placed workspace with `from` changed by `change`.
fn with(from: &str, change: impl FnOnce(&mut Package)) -> Workspace {
    let mut workspace = placed();
    change(
        workspace
            .packages
            .iter_mut()
            .find(|package| package.name == from)
            .expect("the crate is in the table"),
    );
    workspace
}

fn naming(from: &str, to: &str, kind: Kind) -> Vec<String> {
    let workspace = with(from, |package| {
        package.dependencies.push(Dependency {
            name: to.to_owned(),
            kind,
        });
    });
    said(&workspace)
}

fn said(workspace: &Workspace) -> Vec<String> {
    violations(workspace)
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_workspace_with_no_edges_breaks_nothing() {
    assert_eq!(said(&placed()).len(), 0);
}

#[test]
fn a_lower_layer_may_be_named_and_a_crate_the_table_does_not_place_is_not_judged() {
    assert_eq!(naming("reef-formats", "reef-model", Kind::Normal).len(), 0);
    assert_eq!(naming("reef-cli", "reef-model", Kind::Normal).len(), 0);
    assert_eq!(naming("reef-model", "serde", Kind::Normal).len(), 0);
}

#[test]
fn its_own_layer_and_a_higher_one_may_not_whatever_the_kind() {
    for kind in [Kind::Normal, Kind::Dev, Kind::Build] {
        assert_eq!(
            naming("reef-formats", "reef-memory", kind),
            [
                "reef-formats depends on reef-memory, which is in its own layer or a higher one; move what it needs into a lower layer"
            ]
        );
        assert_eq!(naming("reef-model", "reef-cli", kind).len(), 1);
    }
}

#[test]
fn the_tooling_neither_names_nor_is_named() {
    for (from, to) in [("reef-arch", "reef-model"), ("reef-cli", "reef-arch")] {
        assert_eq!(
            naming(from, to, Kind::Normal),
            [format!(
                "{from} depends on {to}, and the tooling neither names nor is named by a crate"
            )]
        );
    }
}

#[test]
fn a_core_crate_reaches_no_runtime_and_another_may() {
    let reaching = |package: &mut Package| {
        package.reaches.insert(
            "tokio".to_owned(),
            vec!["axum".to_owned(), "tokio".to_owned()],
        );
    };
    assert_eq!(
        said(&with("reef-checks", reaching)),
        [
            "reef-checks is a core crate and reaches a runtime through axum -> tokio; move that code out of the core"
        ]
    );
    assert_eq!(said(&with("reef-server", reaching)).len(), 0);
}

#[test]
fn no_crate_names_an_http_client_but_a_test_may() {
    assert_eq!(
        naming("reef-engines", "ureq", Kind::Normal),
        ["reef-engines names ureq; send the request through lunarlight-egress"]
    );
    assert_eq!(naming("reef-engines", "ureq", Kind::Build).len(), 1);
    assert_eq!(naming("reef-engines", "ureq", Kind::Dev).len(), 0);
}

#[test]
fn a_clippy_toml_is_where_the_table_has_one() {
    assert_eq!(
        said(&with("reef-model", |package| package.own_clippy_config = true)),
        [
            "reef-model carries a clippy.toml, which lifts the workspace's bans on ambient I/O; delete it, or say why in crates/reef-arch/src/table.rs"
        ]
    );
    assert_eq!(
        said(&with("reef-cli", |package| package.own_clippy_config = false)),
        ["reef-cli carries no clippy.toml, which the table gives it; make its row an ordinary one"]
    );
}

#[test]
fn every_crate_has_a_row_and_every_row_a_crate() {
    let mut workspace = placed();
    workspace
        .packages
        .retain(|package| package.name != "reef-mcp");
    workspace.packages.push(Package {
        name: "reef-new".to_owned(),
        ..Package::default()
    });
    assert_eq!(
        said(&workspace),
        [
            "reef-new is in no layer; give it a row in crates/reef-arch/src/table.rs",
            "the table places reef-mcp, which is not in the workspace; remove its row"
        ]
    );
}
