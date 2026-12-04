//! The rules read a workspace from disk as they would read this one: a
//! small workspace is written to a directory of its own, each rule is asked
//! about it, and the directory is removed.

use std::fs;
use std::path::{Path, PathBuf};

use reef_arch::workspace::Kind;
use reef_arch::{ReadError, Workspace, source};

/// A directory of this test's own, removed when the test ends however it
/// ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("reef-arch-{}-{name}", std::process::id()));
        fs::create_dir_all(&root).expect("the directory is made");
        Self(root.canonicalize().expect("the directory exists"))
    }

    fn write(&self, path: &str, contents: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().expect("a file is in a directory"))
            .expect("the directory is made");
        fs::write(path, contents).expect("the file is written");
    }

    fn member(&self, name: &str, rest: &str) {
        self.write(
            &format!("crates/{name}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n{rest}"
            ),
        );
    }

    /// Writes the lockfile, which `Workspace::read` will not.
    fn lock(&self) {
        cargo_metadata::MetadataCommand::new()
            .manifest_path(self.0.join("Cargo.toml"))
            .other_options(vec!["--offline".to_owned()])
            .exec()
            .expect("cargo resolves a workspace of paths without the network");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A directory that is left behind is the system's to clear.
        let _ = fs::remove_dir_all(&self.0);
    }
}

const WORKSPACE: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n";
const LINTS: &str = "[lints]\nworkspace = true\n";
const ROOT: &str = "//! A crate.\n\n#![forbid(unsafe_code)]\n";

fn package<'a>(workspace: &'a Workspace, name: &str) -> &'a reef_arch::workspace::Package {
    workspace
        .packages
        .iter()
        .find(|package| package.name == name)
        .expect("the crate is a member")
}

#[test]
fn a_workspace_is_read_with_each_kind_of_dependency_and_what_it_reaches() {
    let scratch = Scratch::new("kinds");
    scratch.write("Cargo.toml", WORKSPACE);
    scratch.member(
        "app",
        "[dependencies]\nlib = { path = \"../lib\" }\n\n[dev-dependencies]\ntested = { path = \"../tested\" }\n\n[build-dependencies]\nbuilder = { path = \"../builder\" }\n",
    );
    scratch.write("crates/app/src/lib.rs", ROOT);
    scratch.write("crates/app/build.rs", "fn main() {}\n");
    scratch.member("lib", "[dependencies]\ndeep = { path = \"../deep\" }\n");
    scratch.write("crates/lib/src/lib.rs", ROOT);
    for name in ["deep", "tested", "builder"] {
        scratch.member(name, "");
        scratch.write(&format!("crates/{name}/src/lib.rs"), ROOT);
    }
    scratch.write("crates/deep/clippy.toml", "");
    scratch.lock();

    let workspace = Workspace::read(&scratch.0).expect("the workspace is read");
    assert_eq!(workspace.root, scratch.0);
    let app = package(&workspace, "app");
    let declared: Vec<(&str, Kind)> = app
        .dependencies
        .iter()
        .map(|dependency| (dependency.name.as_str(), dependency.kind))
        .collect();
    assert_eq!(declared.len(), 3);
    assert!(declared.contains(&("lib", Kind::Normal)));
    assert!(declared.contains(&("tested", Kind::Dev)));
    assert!(declared.contains(&("builder", Kind::Build)));
    assert_eq!(
        app.reaches.get("deep").map(Vec::as_slice),
        Some(["lib".to_owned(), "deep".to_owned()].as_slice()),
        "the chain says which dependency leads there"
    );
    assert!(!app.reaches.contains_key("tested"));
    assert!(!app.reaches.contains_key("builder"));
    assert_eq!(
        app.roots,
        [scratch.0.join("crates/app/src/lib.rs")],
        "a build script is not code the crate ships"
    );
    assert!(package(&workspace, "deep").own_clippy_config);
    assert!(!app.own_clippy_config);
}

#[test]
fn a_workspace_without_its_lockfile_is_not_read() {
    let scratch = Scratch::new("unlocked");
    scratch.write("Cargo.toml", WORKSPACE);
    scratch.member("lib", "");
    scratch.write("crates/lib/src/lib.rs", ROOT);
    let error = Workspace::read(&scratch.0).expect_err("there is no lockfile to judge");
    assert!(matches!(error, ReadError::Metadata(_)));
    assert!(
        error
            .to_string()
            .starts_with("cargo metadata did not answer: ")
    );
}

#[test]
fn every_source_of_a_workspace_on_disk_is_judged() {
    let scratch = Scratch::new("sources");
    scratch.write(
        "Cargo.toml",
        &format!("{WORKSPACE}\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n"),
    );
    // Takes the lints and forbids `unsafe`. One file is test code by its
    // own first line, and one by the file that declares it.
    scratch.member("kept", LINTS);
    scratch.write(
        "crates/kept/src/lib.rs",
        &format!("{ROOT}mod only;\n#[cfg(test)]\nmod tests;\nmod deep;\n"),
    );
    scratch.write(
        "crates/kept/src/only.rs",
        "#![cfg(test)]\nfn a() { Some(1).unwrap(); }\n",
    );
    scratch.write(
        "crates/kept/src/only/inner.rs",
        "fn b() { Some(1).unwrap(); }\n",
    );
    scratch.write("crates/kept/src/tests.rs", "fn c() { Some(1).unwrap(); }\n");
    scratch.write(
        "crates/kept/src/deep/mod.rs",
        "fn d() { Some(1).unwrap(); }\n",
    );
    scratch.write("crates/kept/src/notes.txt", "Some(1).unwrap();\n");
    // Takes no lints, and its root does not forbid `unsafe`.
    scratch.member("loose", "");
    scratch.write("crates/loose/src/lib.rs", "//! A crate.\n");
    // Has no `src/` at all.
    scratch.member("flat", &format!("[lib]\npath = \"lib.rs\"\n\n{LINTS}"));
    scratch.write("crates/flat/lib.rs", ROOT);
    scratch.lock();

    let workspace = Workspace::read(&scratch.0).expect("the workspace is read");
    let found: Vec<String> = source::findings(&workspace)
        .expect("every source is read")
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        found,
        [
            "crates/kept/src/deep/mod.rs:1: `unwrap(` outside #[cfg(test)]; answer an error value instead",
            "crates/loose/Cargo.toml:1: does not take the workspace's lints; add `[lints]` with `workspace = true`",
            "crates/loose/src/lib.rs:1: is a crate root without `#![forbid(unsafe_code)]`",
        ]
    );
}

#[test]
fn a_source_that_cannot_be_read_is_an_error_naming_it() {
    let nowhere = Path::new(env!("CARGO_MANIFEST_DIR")).join("no-such-directory");
    let workspace = Workspace {
        root: nowhere.clone(),
        packages: vec![reef_arch::workspace::Package {
            name: "reef-model".to_owned(),
            directory: nowhere.clone(),
            ..Default::default()
        }],
    };
    let error = source::findings(&workspace).expect_err("there is no manifest to read");
    assert!(error.to_string().starts_with(&format!(
        "{} could not be read: ",
        nowhere.join("Cargo.toml").display()
    )));
}
