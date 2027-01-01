//! The project's files on a branch of its repository.
//!
//! `lunarlight-files-forge` reads and writes them one at a time, each write a
//! commit. An edit writes a catalog, the record beside it and the memory, and
//! is one commit here: whoever reads the branch sees all of it or none, and it
//! is made only where every file still is what the edit read, whoever moved
//! the branch in between.

use std::sync::Arc;

use lunarlight_files::{Below, Cursor, EntryKind, Files as _, FilesError, Place, Walk};
use lunarlight_files_forge::{BranchFiles, Error, Expect};
use lunarlight_forge::Author;
use lunarlight_http::Http;
use reef_auth::Log;
use reef_config::{Author as Named, Config};
use reef_engines::project::{self, Instead, Uncommitted, Written};
use reef_server::{Checkout, Unlisted};
use reef_workflow::By;

/// The most bytes of one file that are read, as a run reads one of a checkout.
pub(crate) const MOST: u64 = 64 << 20;

/// The most files of a branch that are listed, and how many at once: more than
/// a repository that people work in has. Every file counts, a catalog or not.
const FILES: usize = 100_000;
const PAGE: usize = 10_000;

/// The files of a project on a branch.
pub struct Branch<H> {
    files: Arc<BranchFiles<H>>,
    config: Config,
    log: Log,
}

impl<H> std::fmt::Debug for Branch<H> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Branch")
            .field("files", &self.files)
            .finish_non_exhaustive()
    }
}

impl<H: Http> Branch<H> {
    /// The project `config` configures, in `files`. `log` is told why a forge
    /// did not answer, which whoever translates is not.
    pub const fn new(files: Arc<BranchFiles<H>>, config: Config, log: Log) -> Self {
        Self { files, config, log }
    }

    /// The path of every file on the branch that is one of a project's, at one
    /// commit; nothing where the branch is not there.
    async fn listed(&self) -> Result<Option<Vec<String>>, FilesError> {
        let walk = Walk::deep().at_most(FILES).by(PAGE);
        let mut after = Cursor::start();
        let mut paths = Vec::new();
        loop {
            let page = self.files.walk(Place::Root, walk, &after).await?;
            let Some(page) = page else {
                return Ok(None);
            };
            let (found, next) = page.into_parts();
            let files = found.iter().filter(|one| one.kind() == EntryKind::File);
            let files = files.map(lunarlight_files::Found::path);
            let own =
                files.filter(|path| path.parents().iter().all(|name| project::is_walked(name)));
            paths.extend(own.map(|path| path.as_str().to_owned()));
            match next {
                Some(next) => after = next,
                None => return Ok(Some(paths)),
            }
        }
    }

    /// Whom a commit of an edit by `by` names as its author: nobody where it
    /// is no person, the project does not ask for it, or `reef.toml` gives no
    /// address for them, as for whoever was invited.
    fn author(&self, by: &By) -> Option<Author> {
        let By::Person(id) = by else {
            return None;
        };
        let member = self.config.people.get(id)?;
        let asked = self.config.publish.author == Named::Person;
        asked.then(|| Author::new(id, &member.email))
    }

    /// `written` as one commit, by whoever edited it.
    async fn committed(&self, written: &[Written], by: &By) -> Result<(), Refused> {
        let paths = written.iter().map(|file| Below::new(&file.path));
        let paths = paths.collect::<Result<Vec<Below>, _>>();
        let paths = paths.map_err(|error| Refused::Unwritten(error.to_string()))?;
        let held = self.files.held_many(&paths, MOST).await?;
        let mut stage = self.files.stage();
        if let Some(author) = self.author(by) {
            stage = stage.by(author);
        }
        for ((file, path), held) in written.iter().zip(&paths).zip(held) {
            let expect = match (held, &file.before) {
                (None, None) => Expect::Absent,
                (Some(held), Some(before)) if held.contents() == before => {
                    Expect::At(held.revision().clone())
                }
                _ => return Err(Refused::Changed(file.path.clone())),
            };
            // A state sidecar left without a record is no file.
            stage = match expect {
                Expect::At(revision) if file.after.is_empty() => stage.remove(path, revision),
                expect => stage.put(path, file.after.clone(), expect),
            };
        }
        stage.commit().await?;
        Ok(())
    }
}

/// Why a commit was not made.
enum Refused {
    /// What is at this path is not what the edit read.
    Changed(String),
    Unwritten(String),
}

impl From<FilesError> for Refused {
    fn from(error: FilesError) -> Self {
        Self::Unwritten(error.to_string())
    }
}

impl From<Error> for Refused {
    fn from(error: Error) -> Self {
        match error {
            Error::Conflict { paths } => Self::Changed(paths.join("`, `")),
            other => Self::Unwritten(other.to_string()),
        }
    }
}

impl<H: Http + Send> Checkout for Branch<H> {
    /// Every file at one commit of the branch, as a checkout of it would list
    /// them. The files of the test language are left out by where they are.
    /// `reef pseudo` has git ignore them, so the branch holds none it recorded
    /// elsewhere.
    async fn paths(&self) -> Result<Vec<String>, Unlisted> {
        let why = match self.listed().await {
            Ok(Some(paths)) => return Ok(project::untested(&self.config, paths, &|_| None)),
            Ok(None) => "it is not there, or the token does not reach it".to_owned(),
            Err(error) => error.to_string(),
        };
        (self.log)(&format!("the branch could not be listed: {why}"));
        Err(Unlisted)
    }

    /// All of them, at one commit: the branch is asked where it is, for its
    /// tree, and for the files that are there, a hundred at once on GitHub.
    /// Where one cannot be read none is here, and each is read by itself, which
    /// says which it is.
    async fn together(&self, paths: &[String]) -> Instead {
        let paths = paths.iter().filter_map(|path| Below::new(path).ok());
        let paths: Vec<Below> = paths.collect();
        let held = self.files.held_many(&paths, MOST).await;
        let held = held.unwrap_or_default().into_iter();
        let named = paths.iter().map(|path| path.as_str().to_owned());
        let held = held.map(|held| held.map(|held| held.contents().to_vec()));
        named.zip(held).collect()
    }

    async fn commit(&self, written: &[Written], by: &By) -> Result<(), Uncommitted> {
        let Some(first) = written.first() else {
            return Ok(());
        };
        match self.committed(written, by).await {
            Ok(()) => Ok(()),
            Err(Refused::Changed(path)) => Err(Uncommitted::Changed(path)),
            Err(Refused::Unwritten(why)) => {
                (self.log)(&format!("an edit was not committed: {why}"));
                // A commit is of all of them, and the first stands for it.
                let path = first.path.clone();
                Err(Uncommitted::Unwritten { path, why })
            }
        }
    }
}

#[cfg(test)]
mod tests;
