//! The one table that places every crate of the workspace.
//!
//! Every rule in this crate reads its facts from here, so a package that adds
//! or moves a crate changes a row of [`CRATES`] and nothing else. SPEC 4.1 is
//! the prose form of this table, and the two change together.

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
    /// What people and programs reach it through.
    Surfaces,
    /// The binary that puts the rest together.
    Binary,
    /// Outside the order: the tooling that checks the workspace. It names no
    /// crate, and no crate names it.
    Tooling,
}

/// One row of the table: a crate and its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crate {
    /// The crate's package name.
    pub name: &'static str,
    /// The layer it is in.
    pub layer: Layer,
    /// Whether it is a core crate: it reaches no async runtime, and builds for
    /// `wasm32-unknown-unknown` and `wasm32-wasip2`, because the Worker runs it.
    pub core: bool,
    /// Whether it carries a `clippy.toml` of its own. Clippy reads the nearest
    /// one and no other, so it lifts the workspace's bans on ambient I/O.
    pub own_clippy: bool,
}

const fn native(name: &'static str, layer: Layer) -> Crate {
    Crate {
        name,
        layer,
        core: false,
        own_clippy: false,
    }
}

const fn core(name: &'static str, layer: Layer) -> Crate {
    Crate {
        core: true,
        ..native(name, layer)
    }
}

const fn own_clippy(name: &'static str, layer: Layer) -> Crate {
    Crate {
        own_clippy: true,
        ..native(name, layer)
    }
}

/// Every crate of the workspace. A crate that is not listed here fails the
/// placement rule, and so does a row whose crate no longer exists.
pub const CRATES: &[Crate] = &[
    core("reef-model", Layer::Model),
    native("reef-config", Layer::Files),
    core("reef-formats", Layer::Files),
    // The deployed editor shows memory and glossary hits from the Worker.
    core("reef-memory", Layer::Files),
    native("reef-scan", Layer::Work),
    core("reef-checks", Layer::Work),
    // The Worker translates on a push, so it assembles context too. Capturing
    // screenshots (level 3) needs a browser and stays out of this crate.
    core("reef-context", Layer::Work),
    core("reef-workflow", Layer::Work),
    native("reef-typed", Layer::Work),
    // The engines are handed nothing but what `reef-context` assembled, so
    // they sit above it. The Worker translates on a push, so they build for
    // wasm32 too: every request goes through a `lunarlight-http` port.
    core("reef-engines", Layer::Translate),
    native("reef-store", Layer::Surfaces),
    native("reef-server", Layer::Surfaces),
    native("reef-auth", Layer::Surfaces),
    native("reef-editor", Layer::Surfaces),
    native("reef-mcp", Layer::Surfaces),
    // The application: it owns argv, the environment and the files.
    own_clippy("reef-cli", Layer::Binary),
    // Reads the manifests and the sources from disk.
    own_clippy("reef-arch", Layer::Tooling),
];

/// The crates a core crate may not reach through its normal dependencies: the
/// async runtimes, the macro that boxes every future, and the HTTP stack that
/// brings a runtime with it.
pub const RUNTIMES: &[&str] = &["tokio", "async-std", "async-trait", "reqwest", "hyper"];

/// The HTTP clients no crate may name. Every request goes through
/// `lunarlight-egress`, so that what leaves has been redacted (AGENTS.md,
/// rule 2). A client `lunarlight-egress` brings itself is not named here.
pub const CLIENTS: &[&str] = &[
    "attohttpc",
    "awc",
    "curl",
    "gloo-net",
    "isahc",
    "minreq",
    "reqwest",
    "surf",
    "ureq",
];

/// The row for `name`, if the table places it.
#[must_use]
pub fn find(name: &str) -> Option<&'static Crate> {
    CRATES.iter().find(|row| row.name == name)
}

/// The core crates, in the table's order.
pub fn core_crates() -> impl Iterator<Item = &'static str> {
    CRATES.iter().filter(|row| row.core).map(|row| row.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layers_are_ordered_as_spec_4_1_orders_them() {
        assert!(Layer::Model < Layer::Files);
        assert!(Layer::Files < Layer::Work);
        assert!(Layer::Work < Layer::Translate);
        assert!(Layer::Translate < Layer::Surfaces);
        assert!(Layer::Surfaces < Layer::Binary);
    }

    #[test]
    fn the_core_crates_are_the_ones_the_worker_runs() {
        let core: Vec<&str> = core_crates().collect();
        assert_eq!(
            core,
            [
                "reef-model",
                "reef-formats",
                "reef-memory",
                "reef-checks",
                "reef-context",
                "reef-workflow",
                "reef-engines"
            ]
        );
    }

    #[test]
    fn only_the_binary_and_the_tooling_carry_a_clippy_toml() {
        let own: Vec<&str> = CRATES
            .iter()
            .filter(|row| row.own_clippy)
            .map(|row| row.name)
            .collect();
        assert_eq!(own, ["reef-cli", "reef-arch"]);
    }

    #[test]
    fn a_crate_is_found_by_its_name() {
        assert_eq!(find("reef-cli").map(|row| row.layer), Some(Layer::Binary));
        assert_eq!(find("reef"), None);
    }

    /// The rows are built when the crate is compiled, so the makers are run
    /// here once more, where a wrong default can be seen.
    #[test]
    fn each_maker_fills_a_row_with_its_defaults() {
        let plain = std::hint::black_box(native)("a", Layer::Files);
        assert_eq!(plain.name, "a");
        assert_eq!(plain.layer, Layer::Files);
        assert!(!plain.core);
        assert!(!plain.own_clippy);
        let worker = std::hint::black_box(core)("a", Layer::Files);
        assert_eq!(
            worker,
            Crate {
                core: true,
                ..plain
            }
        );
        let outside = std::hint::black_box(own_clippy)("a", Layer::Files);
        assert_eq!(
            outside,
            Crate {
                own_clippy: true,
                ..plain
            }
        );
    }
}
