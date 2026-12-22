//! `reef publish`: what was exported, committed through a forge's API.

use std::fmt;

use lunarlight_forge::{Change, Error, MOST_CHANGED, NewPull, Repository, Revision, run};
use lunarlight_http::Http;
use lunarlight_shown::Shown;
use reef_config::{Onto, Publish};

/// What `reef publish` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Published {
    /// The files already say what was exported, so nothing was committed.
    Unchanged,
    /// Committed straight onto the base.
    Committed {
        /// The base.
        branch: String,
        /// The sha of each commit, in order: one for each
        /// [`MOST_CHANGED`] files.
        commits: Vec<String>,
    },
    /// Committed onto a branch made from the base for it, with a pull
    /// request opened into the base.
    Opened {
        /// The branch.
        branch: String,
        /// The sha of each commit, in order.
        commits: Vec<String>,
        /// Where the pull request is.
        url: String,
    },
    /// Committed onto the branch, which was there already. The pull request
    /// opened when it was made carries the commits where it is still open;
    /// keeping one pull request up to date waits for `lunarlight-forge`.
    Onto {
        /// The branch.
        branch: String,
        /// The sha of each commit, in order.
        commits: Vec<String>,
    },
}

/// Why `reef publish` did not publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishError<E> {
    /// The forge refused, or could not be reached. A file that changed
    /// since it was read is refused as a conflict, with nothing written.
    Forge(Error),
    /// The branch to publish into is not there, or the repository names no
    /// default branch where `[publish] base` names none.
    NoBase(Option<String>),
    /// A file could not be exported.
    Unexported {
        /// Its path.
        path: String,
        /// Why not.
        error: E,
    },
}

impl<E> From<Error> for PublishError<E> {
    fn from(error: Error) -> Self {
        Self::Forge(error)
    }
}

impl<E: fmt::Display> fmt::Display for PublishError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Forge(error) => write!(f, "the forge did not take it: {error}"),
            Self::NoBase(Some(base)) => write!(
                f,
                "there is no branch `{}` to publish into; set `[publish] base`",
                Shown(base)
            ),
            Self::NoBase(None) => f.write_str(
                "the repository names no default branch to publish into; set `[publish] base`",
            ),
            Self::Unexported { path, error } => write!(f, "{}: {error}", Shown(path)),
        }
    }
}

impl<E: fmt::Debug + fmt::Display> std::error::Error for PublishError<E> {}

/// One file to write: its path, the revision it replaces, and its bytes.
type Written = (String, Option<Revision>, Vec<u8>);

/// What makes a file's bytes from what the branch holds of it.
type Make<'m, E> = dyn FnMut(&str, Option<&[u8]>) -> Result<Option<Vec<u8>>, E> + Send + 'm;

/// Publishes the files at `paths` of `repository` as `settings` say, each
/// as `make` makes it from what the branch holds, sending through `http`.
///
/// `make` is handed a file's path and its bytes, none where there is no
/// file, and answers what the file is to hold, or none to leave it be. Only
/// a file whose bytes change is committed, and each is written only at the
/// revision it was read at, so a file someone changed in between is refused
/// and not overwritten.
///
/// Straight onto the base ([`Onto::Commit`]), the files are read there and
/// committed there. With a pull request ([`Onto::Pull`]), they are read on
/// `[publish] branch` where it is, and on the base where it is not; the
/// branch is then made from the base, committed onto, and a pull request is
/// opened from it. A branch that is there already is committed onto, and no
/// pull request is opened. More than [`MOST_CHANGED`] files are committed a
/// [`MOST_CHANGED`] at a time.
///
/// # Errors
///
/// As [`PublishError`] says. What was committed before the error stays.
pub async fn publish<H, E>(
    http: &H,
    repository: &Repository,
    settings: &Publish,
    paths: &[String],
    make: &mut Make<'_, E>,
) -> Result<Published, PublishError<E>>
where
    H: Http + ?Sized,
{
    let base = if let Some(base) = &settings.base {
        base.clone()
    } else {
        let details = run(repository.details(), http).await?;
        let base = details
            .as_ref()
            .and_then(|details| details.default_branch());
        base.ok_or(PublishError::NoBase(None))?.to_owned()
    };
    let title = settings.title.as_str();
    match settings.into {
        Onto::Commit => {
            let written = read(http, repository, &base, paths, make).await?;
            if written.is_empty() {
                return Ok(Published::Unchanged);
            }
            let commits = commit(http, repository, &base, title, written).await?;
            Ok(Published::Committed {
                branch: base,
                commits,
            })
        }
        Onto::Pull => {
            let head = settings.branch.clone();
            let there = run(repository.branch(&head)?, http).await?.is_some();
            let from = if there { &head } else { &base };
            let written = read(http, repository, from, paths, make).await?;
            if written.is_empty() {
                return Ok(Published::Unchanged);
            }
            if !there {
                let tip = run(repository.branch(&base)?, http).await?;
                let tip = tip.ok_or_else(|| PublishError::NoBase(Some(base.clone())))?;
                run(repository.create_branch(&head, tip.sha())?, http).await?;
            }
            let commits = commit(http, repository, &head, title, written).await?;
            if there {
                return Ok(Published::Onto {
                    branch: head,
                    commits,
                });
            }
            let pull = NewPull::new(title, &head, &base);
            let pull = run(repository.open_pull(&pull)?, http).await?;
            Ok(Published::Opened {
                branch: head,
                commits,
                url: pull.url().to_owned(),
            })
        }
    }
}

/// The files of `paths` on `branch` whose bytes `make` changes.
async fn read<H, E>(
    http: &H,
    repository: &Repository,
    branch: &str,
    paths: &[String],
    make: &mut Make<'_, E>,
) -> Result<Vec<Written>, PublishError<E>>
where
    H: Http + ?Sized,
{
    let mut written = Vec::new();
    for path in paths {
        let file = run(repository.file(branch, path)?, http).await?;
        let there = file.as_ref().map(lunarlight_forge::File::content);
        let wanted = make(path, there).map_err(|error| PublishError::Unexported {
            path: path.clone(),
            error,
        })?;
        match wanted {
            Some(bytes) if Some(bytes.as_slice()) != there => {
                let revision = file.map(|file| file.revision().clone());
                written.push((path.clone(), revision, bytes));
            }
            _ => {}
        }
    }
    Ok(written)
}

/// Commits `written` onto `branch`, a [`MOST_CHANGED`] files at a time, and
/// answers each commit's sha.
async fn commit<H, E>(
    http: &H,
    repository: &Repository,
    branch: &str,
    title: &str,
    written: Vec<Written>,
) -> Result<Vec<String>, PublishError<E>>
where
    H: Http + ?Sized,
{
    let mut commits = Vec::new();
    for files in written.chunks(MOST_CHANGED) {
        let mut change = Change::new(title);
        for (path, revision, bytes) in files {
            change = match revision {
                Some(revision) => change.update(path, bytes.clone(), revision.clone()),
                None => change.create(path, bytes.clone()),
            };
        }
        let committed = run(repository.commit_files(branch, &change)?, http).await?;
        commits.push(committed.commit().to_owned());
    }
    Ok(commits)
}
