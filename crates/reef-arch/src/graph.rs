//! The rules over the dependency graph.
//!
//! [`violations`] names every edge the layers refuse (SPEC 4.1), every runtime
//! a core crate reaches, every HTTP client a crate names, and every
//! `clippy.toml` the table does not allow. It reads only a [`Workspace`], so
//! each rule is tested against a graph built by hand as well as the real one.

use std::fmt;

use crate::table::{self, CLIENTS, Crate, Layer, RUNTIMES};
use crate::workspace::{Kind, Workspace};

/// One way the workspace breaks a rule of its dependency graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// A workspace crate the table does not place.
    Unplaced {
        /// The crate.
        name: String,
    },
    /// A row of the table whose crate is not in the workspace.
    Stale {
        /// The crate the row names.
        name: String,
    },
    /// A crate naming a crate of its own layer or a higher one.
    Upward {
        /// The naming crate.
        from: String,
        /// The named crate.
        to: String,
    },
    /// An edge to or from the tooling, which stands outside the layers.
    Tooling {
        /// The naming crate.
        from: String,
        /// The named crate.
        to: String,
    },
    /// A core crate reaching an async runtime or an HTTP stack through its
    /// normal dependencies.
    Runtime {
        /// The core crate.
        from: String,
        /// The dependencies that lead to the runtime, ending with it.
        chain: Vec<String>,
    },
    /// A crate naming an HTTP client.
    Client {
        /// The naming crate.
        from: String,
        /// The client.
        client: String,
    },
    /// A `clippy.toml` beside a crate the table gives none, or none beside
    /// one it gives one.
    Clippy {
        /// The crate.
        name: String,
        /// Whether the table gives it one.
        allowed: bool,
    },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unplaced { name } => write!(
                f,
                "{name} is in no layer; give it a row in crates/reef-arch/src/table.rs"
            ),
            Self::Stale { name } => write!(
                f,
                "the table places {name}, which is not in the workspace; remove its row"
            ),
            Self::Upward { from, to } => write!(
                f,
                "{from} depends on {to}, which is in its own layer or a higher one; move what it needs into a lower layer"
            ),
            Self::Tooling { from, to } => write!(
                f,
                "{from} depends on {to}, and the tooling neither names nor is named by a crate"
            ),
            Self::Runtime { from, chain } => write!(
                f,
                "{from} is a core crate and reaches a runtime through {}; move that code out of the core",
                chain.join(" -> ")
            ),
            Self::Client { from, client } => write!(
                f,
                "{from} names {client}; send the request through lunarlight-egress"
            ),
            Self::Clippy {
                name,
                allowed: false,
            } => write!(
                f,
                "{name} carries a clippy.toml, which lifts the workspace's bans on ambient I/O; delete it, or say why in crates/reef-arch/src/table.rs"
            ),
            Self::Clippy {
                name,
                allowed: true,
            } => write!(
                f,
                "{name} carries no clippy.toml, which the table gives it; make its row an ordinary one"
            ),
        }
    }
}

/// Every way `workspace` breaks a rule of its dependency graph, in the order
/// its packages are listed.
#[must_use]
pub fn violations(workspace: &Workspace) -> Vec<Violation> {
    let mut found = Vec::new();
    for package in &workspace.packages {
        let name = || package.name.clone();
        let Some(from) = table::find(&package.name) else {
            found.push(Violation::Unplaced { name: name() });
            continue;
        };
        for dependency in &package.dependencies {
            if let Some(to) = table::find(&dependency.name) {
                found.extend(edge(from, to));
            }
            if dependency.kind != Kind::Dev && CLIENTS.contains(&dependency.name.as_str()) {
                found.push(Violation::Client {
                    from: name(),
                    client: dependency.name.clone(),
                });
            }
        }
        if from.core {
            found.extend(RUNTIMES.iter().filter_map(|runtime| {
                package
                    .reaches
                    .get(*runtime)
                    .map(|chain| Violation::Runtime {
                        from: name(),
                        chain: chain.clone(),
                    })
            }));
        }
        if package.own_clippy_config != from.own_clippy {
            found.push(Violation::Clippy {
                name: name(),
                allowed: from.own_clippy,
            });
        }
    }
    found.extend(
        table::CRATES
            .iter()
            .filter(|row| {
                !workspace
                    .packages
                    .iter()
                    .any(|package| package.name == row.name)
            })
            .map(|row| Violation::Stale {
                name: row.name.to_owned(),
            }),
    );
    found
}

/// The layer rule for one edge between two placed crates.
fn edge(from: &Crate, to: &Crate) -> Option<Violation> {
    let (tooling, upward) = (
        from.layer == Layer::Tooling || to.layer == Layer::Tooling,
        to.layer >= from.layer,
    );
    let (from, to) = (from.name.to_owned(), to.name.to_owned());
    if tooling {
        Some(Violation::Tooling { from, to })
    } else {
        upward.then_some(Violation::Upward { from, to })
    }
}

#[cfg(test)]
mod tests;
