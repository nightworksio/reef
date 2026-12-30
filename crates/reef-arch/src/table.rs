//! The one table that places every crate of the workspace.
//!
//! Every rule in this crate reads its facts from here, so a package that adds
//! or moves a crate changes a row of [`TABLE`] and nothing else. SPEC 4.1 is
//! the prose form of this table, and the two change together.

use lunarlight_arch::{Bans, Reach, Role, Row, Table};

/// The layers of SPEC 4.1, lowest first.
///
/// The order of the variants is the order of the layers: a crate may name a
/// crate whose layer compares as less than its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// The types every other crate speaks.
    Model,
    /// What is read from the repository: configuration, catalogs, memory.
    Files,
    /// What is done with it: scan, check, assemble context, move through the
    /// workflow.
    Work,
    /// What proposes translations, from the context and the checks of the
    /// work below.
    Translate,
    /// What keeps the state between runs: the store, and the sync of the
    /// files with it, which the surfaces above serve from.
    Keep,
    /// What people and programs reach it through.
    Surfaces,
    /// The binary and the Worker, each of which puts the rest together.
    Binary,
    /// Outside the order: the tooling that checks the workspace. It names no
    /// crate, and no crate names it.
    Tooling,
}

/// Every crate of the workspace. A crate that is not listed here fails the
/// placement rule, and so does a row whose crate no longer exists.
///
/// A core crate is one the Worker runs: it reaches no async runtime, and
/// builds for `wasm32-unknown-unknown` and `wasm32-wasip2`. A host crate runs
/// natively alone.
const CRATES: &[Row<Layer>] = &[
    Row::new("reef-model", Layer::Model, Role::Core),
    Row::new("reef-config", Layer::Files, Role::Host),
    Row::new("reef-formats", Layer::Files, Role::Core),
    // The deployed editor shows memory and glossary hits from the Worker.
    Row::new("reef-memory", Layer::Files, Role::Core),
    Row::new("reef-scan", Layer::Work, Role::Host),
    Row::new("reef-checks", Layer::Work, Role::Core),
    // The Worker translates on a push, so it assembles context too. Capturing
    // screenshots (level 3) needs a browser and stays out of this crate.
    Row::new("reef-context", Layer::Work, Role::Core),
    Row::new("reef-workflow", Layer::Work, Role::Core),
    Row::new("reef-typed", Layer::Work, Role::Host),
    // The engines are handed nothing but what `reef-context` assembled, so
    // they sit above it. The Worker translates on a push, so they build for
    // wasm32 too: every request goes through a `lunarlight-http` port.
    Row::new("reef-engines", Layer::Translate, Role::Core),
    // The Worker keeps its state in D1 or a Durable Object through the same
    // store, so it builds for wasm32 too: a store is a `lunarlight-store` port.
    // It sits below the surfaces, as the server serves from it.
    Row::new("reef-store", Layer::Keep, Role::Core),
    Row::new("reef-server", Layer::Surfaces, Role::Host),
    Row::new("reef-auth", Layer::Surfaces, Role::Host),
    Row::new("reef-editor", Layer::Surfaces, Role::Host),
    // It is served over HTTP from the container too, so its tools do no I/O of
    // their own: a host hands them the files, the engines and the time.
    Row::new("reef-mcp", Layer::Surfaces, Role::Core),
    // The application: it owns argv, the environment and the files.
    Row {
        bans: Bans::Own,
        ..Row::new("reef-cli", Layer::Binary, Role::Host)
    },
    // The same for Cloudflare Workers. It is built for
    // `wasm32-unknown-unknown` alone, by `worker.sh`: what it is handed there
    // is the runtime's own.
    // Its build script is the binary's, which embeds the editor.
    Row {
        bans: Bans::Lifts(&["std::env::var", "std::fs::read_dir", "std::fs::write"]),
        ..Row::new("reef-worker", Layer::Binary, Role::Host)
    },
    // Its tests read the manifests and the sources from disk.
    Row {
        bans: Bans::Own,
        ..Row::new("reef-arch", Layer::Tooling, Role::Tooling)
    },
];

/// What a core crate may not reach through its normal dependencies: the async
/// runtimes, the macro that boxes every future, and the HTTP stack that
/// brings a runtime with it.
const RUNTIMES: &[Reach] = &[
    Reach {
        name: "tokio",
        what: "an async runtime",
    },
    Reach {
        name: "async-std",
        what: "an async runtime",
    },
    Reach {
        name: "async-trait",
        what: "a macro that boxes every future",
    },
    Reach {
        name: "reqwest",
        what: "an HTTP client that brings a runtime",
    },
    Reach {
        name: "hyper",
        what: "an HTTP stack that brings a runtime",
    },
];

/// The HTTP clients no crate may name. Every request goes through
/// `lunarlight-egress`, so that what leaves has been redacted (AGENTS.md,
/// rule 2). A client `lunarlight-egress` brings itself is not named here.
const CLIENTS: &[Reach] = &[
    Reach {
        name: "attohttpc",
        what: CLIENT,
    },
    Reach {
        name: "awc",
        what: CLIENT,
    },
    Reach {
        name: "curl",
        what: CLIENT,
    },
    Reach {
        name: "gloo-net",
        what: CLIENT,
    },
    Reach {
        name: "isahc",
        what: CLIENT,
    },
    Reach {
        name: "minreq",
        what: CLIENT,
    },
    Reach {
        name: "reqwest",
        what: CLIENT,
    },
    Reach {
        name: "surf",
        what: CLIENT,
    },
    Reach {
        name: "ureq",
        what: CLIENT,
    },
];

const CLIENT: &str = "an HTTP client, and every request goes through lunarlight-egress";

/// Reef's workspace, as the rules of `lunarlight-arch` read it.
pub const TABLE: Table<Layer> = Table {
    rows: CRATES,
    workspaces: &[],
    file: "crates/reef-arch/src/table.rs",
    prefix: "reef-",
    runtimes: RUNTIMES,
    allows: &[],
    framework: &[],
    refused: CLIENTS,
    dev_only: &["lunarlight-testkit"],
    runs_fakes: &[],
    tested_with: &[],
    optional_only: &[],
    unpublished: true,
    crate_only: &[],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layers_are_ordered_as_spec_4_1_orders_them() {
        assert!(Layer::Model < Layer::Files);
        assert!(Layer::Files < Layer::Work);
        assert!(Layer::Work < Layer::Translate);
        assert!(Layer::Translate < Layer::Keep);
        assert!(Layer::Keep < Layer::Surfaces);
        assert!(Layer::Surfaces < Layer::Binary);
    }

    #[test]
    fn the_core_crates_are_the_ones_the_worker_runs() {
        let core: Vec<&str> = TABLE.core_crates().collect();
        assert_eq!(
            core,
            [
                "reef-model",
                "reef-formats",
                "reef-memory",
                "reef-checks",
                "reef-context",
                "reef-workflow",
                "reef-engines",
                "reef-store",
                "reef-mcp"
            ]
        );
    }

    #[test]
    fn only_the_binary_and_the_tooling_carry_a_clippy_toml_of_their_own() {
        let own: Vec<&str> = CRATES
            .iter()
            .filter(|row| row.bans == Bans::Own)
            .map(|row| row.name)
            .collect();
        assert_eq!(own, ["reef-cli", "reef-arch"]);
        // What the Worker's build script needs, and nothing it runs.
        let lifted = CRATES.iter().filter_map(|row| match row.bans {
            Bans::Lifts(lifted) => Some((row.name, lifted)),
            Bans::Workspace | Bans::Own => None,
        });
        let lifted: Vec<_> = lifted.collect();
        let embeds = ["std::env::var", "std::fs::read_dir", "std::fs::write"];
        assert_eq!(lifted, [("reef-worker", &embeds[..])]);
    }
}
