//! The workspace as the rules read it: its packages, what each declares and
//! reaches, and where its sources are.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use cargo_metadata::{DependencyKind, Metadata, MetadataCommand, Node, PackageId, TargetKind};

/// How a package depends on another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A dependency of the package's own code.
    Normal,
    /// A dependency of its tests, examples and benchmarks only.
    Dev,
    /// A dependency of its build script.
    Build,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Normal => "a normal dependency",
            Self::Dev => "a dev-dependency",
            Self::Build => "a build-dependency",
        })
    }
}

/// One dependency a workspace package declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The depended-on package's name.
    pub name: String,
    /// How it is depended on.
    pub kind: Kind,
}

/// One package of the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Package {
    /// The package's name.
    pub name: String,
    /// The dependencies it declares.
    pub dependencies: Vec<Dependency>,
    /// Every package its normal dependencies reach, transitively, each with
    /// the chain of packages that leads to it, so a violation can say which
    /// dependency to look at.
    pub reaches: BTreeMap<String, Vec<String>>,
    /// The directory its manifest is in.
    pub directory: PathBuf,
    /// The root source file of its library and of each of its binaries.
    pub roots: Vec<PathBuf>,
    /// Whether its directory carries a `clippy.toml` of its own.
    pub own_clippy_config: bool,
}

/// The workspace's packages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Workspace {
    /// The directory the workspace's manifest is in.
    pub root: PathBuf,
    /// Every member of the workspace.
    pub packages: Vec<Package>,
}

/// Why the workspace could not be read.
#[derive(Debug)]
pub enum ReadError {
    /// `cargo metadata` did not answer.
    Metadata(cargo_metadata::Error),
    /// A file or directory the rules read could not be read.
    Io {
        /// What was being read.
        path: PathBuf,
        /// What the operating system said.
        source: std::io::Error,
    },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metadata(error) => write!(f, "cargo metadata did not answer: {error}"),
            Self::Io { path, source } => {
                write!(f, "{} could not be read: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for ReadError {}

impl Workspace {
    /// The workspace whose manifest is in `root`, as `cargo metadata`
    /// describes it.
    ///
    /// The lockfile is not rewritten: a rule is judged against the graph
    /// that is committed.
    ///
    /// # Errors
    ///
    /// When `cargo metadata` fails, which it does when the lockfile is
    /// missing or behind the manifests.
    pub fn read(root: &Path) -> Result<Self, ReadError> {
        let metadata = MetadataCommand::new()
            .manifest_path(root.join("Cargo.toml"))
            .other_options(vec!["--locked".to_owned()])
            .exec()
            .map_err(ReadError::Metadata)?;
        Ok(Self::from_metadata(&metadata))
    }

    /// The workspace `metadata` describes.
    #[must_use]
    pub fn from_metadata(metadata: &Metadata) -> Self {
        let names: BTreeMap<&PackageId, String> = metadata
            .packages
            .iter()
            .map(|package| (&package.id, package.name.to_string()))
            .collect();
        let nodes: BTreeMap<&PackageId, &Node> = metadata
            .resolve
            .iter()
            .flat_map(|resolve| &resolve.nodes)
            .map(|node| (&node.id, node))
            .collect();
        let packages = metadata
            .workspace_packages()
            .into_iter()
            .map(|package| Package {
                name: package.name.to_string(),
                dependencies: package
                    .dependencies
                    .iter()
                    .map(|dependency| Dependency {
                        name: dependency.name.clone(),
                        kind: kind(dependency.kind),
                    })
                    .collect(),
                reaches: reaches(&package.id, &nodes, &names),
                directory: package
                    .manifest_path
                    .parent()
                    .map(|directory| directory.as_std_path().to_path_buf())
                    .unwrap_or_default(),
                roots: package
                    .targets
                    .iter()
                    .filter(|target| target.kind.iter().any(shipped))
                    .map(|target| target.src_path.as_std_path().to_path_buf())
                    .collect(),
                own_clippy_config: package
                    .manifest_path
                    .parent()
                    .is_some_and(|directory| directory.join("clippy.toml").is_file()),
            })
            .collect();
        Self {
            root: metadata.workspace_root.as_std_path().to_path_buf(),
            packages,
        }
    }

    /// `path` as it is written from the workspace's root, for a message.
    #[must_use]
    pub fn label(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .display()
            .to_string()
    }
}

/// Whether a manifest takes the workspace's lints, which is how a crate
/// comes under `unsafe_code = "forbid"` and the bans on `unwrap` and its kin.
#[must_use]
pub fn inherits_lints(manifest: &str) -> bool {
    let mut lines = manifest
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[lints]");
    lines.next().is_some()
        && lines
            .take_while(|line| !line.starts_with('['))
            .any(|line| line.replace(' ', "") == "workspace=true")
}

fn kind(kind: DependencyKind) -> Kind {
    match kind {
        DependencyKind::Development => Kind::Dev,
        DependencyKind::Build => Kind::Build,
        _ => Kind::Normal,
    }
}

/// Whether a target is code the crate ships, rather than a test, an example,
/// a benchmark or a build script.
fn shipped(kind: &TargetKind) -> bool {
    !matches!(
        kind,
        TargetKind::Test | TargetKind::Example | TargetKind::Bench | TargetKind::CustomBuild
    )
}

fn reaches(
    root: &PackageId,
    nodes: &BTreeMap<&PackageId, &Node>,
    names: &BTreeMap<&PackageId, String>,
) -> BTreeMap<String, Vec<String>> {
    let mut seen: BTreeSet<&PackageId> = BTreeSet::new();
    let mut found = BTreeMap::new();
    let mut queue: Vec<(&PackageId, Vec<String>)> = vec![(root, Vec::new())];
    while let Some((id, chain)) = queue.pop() {
        for dependency in nodes.get(id).into_iter().flat_map(|node| &node.deps) {
            let normal = dependency
                .dep_kinds
                .iter()
                .any(|info| info.kind == DependencyKind::Normal);
            // Every package the graph resolves has a name, so only an edge
            // that is not normal, or one already followed, is passed over.
            let (true, Some(name)) = (
                normal && seen.insert(&dependency.pkg),
                names.get(&dependency.pkg),
            ) else {
                continue;
            };
            let mut chain = chain.clone();
            chain.push(name.clone());
            found.insert(name.clone(), chain.clone());
            queue.push((&dependency.pkg, chain));
        }
    }
    found
}

/// Everything directly in `directory`, sorted, so a rule names what it
/// finds in the same order on every machine.
pub(crate) fn entries(directory: &Path) -> Result<Vec<PathBuf>, ReadError> {
    let failed = |source| ReadError::Io {
        path: directory.to_path_buf(),
        source,
    };
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(failed)? {
        paths.push(entry.map_err(failed)?.path());
    }
    paths.sort();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Kind, entries, inherits_lints};

    #[test]
    fn a_directory_that_cannot_be_read_is_an_error_naming_it() {
        let error = entries(Path::new("/no-such-directory")).expect_err("there is none");
        assert!(
            error
                .to_string()
                .starts_with("/no-such-directory could not be read: ")
        );
    }

    #[test]
    fn each_kind_of_dependency_is_named_in_a_message() {
        assert_eq!(Kind::Normal.to_string(), "a normal dependency");
        assert_eq!(Kind::Dev.to_string(), "a dev-dependency");
        assert_eq!(Kind::Build.to_string(), "a build-dependency");
    }

    #[test]
    fn a_manifest_with_the_lints_table_inherits() {
        assert!(inherits_lints(
            "[package]\nname = \"a\"\n\n[lints]\nworkspace = true\n"
        ));
        assert!(inherits_lints(
            "[lints]\n# why\nworkspace=true\n[features]\n"
        ));
    }

    #[test]
    fn a_manifest_without_it_does_not() {
        assert!(!inherits_lints("[package]\nname = \"a\"\n"));
        assert!(!inherits_lints(
            "[lints]\n\n[dependencies]\nworkspace = true\n"
        ));
        assert!(!inherits_lints("[lints.rust]\nunsafe_code = \"allow\"\n"));
        assert!(!inherits_lints("# [lints]\n# workspace = true\n"));
    }
}
