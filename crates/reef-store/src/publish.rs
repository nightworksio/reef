//! `reef publish`: what was exported, committed through a forge's API.

use std::fmt;

use lunarlight_forge::{Error, Kept, MOST_WRITTEN, NewPull, Repository, Wanted, WriteError, run};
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
        /// [`MOST_CHANGED`](lunarlight_forge::MOST_CHANGED) files.
        commits: Vec<String>,
    },
    /// On the branch of `[publish] branch`, made from the base where it was
    /// not there, whose pull request into the base is kept.
    Pulled {
        /// The branch.
        branch: String,
        /// The sha of each commit, in order.
        commits: Vec<String>,
        /// Where the pull request is.
        url: String,
        /// Whether it was opened now, and not one Reef opened before.
        opened: bool,
    },
}

/// Why `reef publish` did not publish.
#[derive(Debug)]
pub enum PublishError<E> {
    /// The forge refused, or could not be reached, with nothing written.
    Forge(Box<Error>),
    /// The branch to publish into is not there, or the repository names no
    /// default branch where `[publish] base` names none.
    NoBase(Option<String>),
    /// Not every file was written: one could not be exported, with nothing
    /// written, or the forge refused one. A file that changed since it was
    /// read is refused as a conflict, and not written over.
    Unwritten {
        /// Why.
        error: WriteError<E>,
        /// The sha of each commit made before it, in order, which stay on
        /// the branch.
        commits: Vec<String>,
    },
    /// The branch holds what was exported, and its pull request could not be
    /// kept: a run after this one keeps it.
    NoPull {
        /// The branch.
        branch: String,
        /// The sha of each commit made, in order.
        commits: Vec<String>,
        /// What the forge refused, or none where it shows the token no
        /// pull requests of the repository.
        error: Option<Box<Error>>,
    },
}

impl<E> From<Error> for PublishError<E> {
    fn from(error: Error) -> Self {
        Self::Forge(Box::new(error))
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
            Self::Unwritten { error, .. } => {
                write!(f, "not everything was published: {error}")
            }
            Self::NoPull { branch, error, .. } => {
                let branch = Shown(branch);
                write!(
                    f,
                    "`{branch}` is committed, but its pull request is not kept: "
                )?;
                match error {
                    Some(error) => write!(f, "{error}"),
                    None => f.write_str("the forge shows none; let the token read and write them"),
                }
            }
        }
    }
}

impl<E: fmt::Debug + fmt::Display> std::error::Error for PublishError<E> {}

/// What makes a file's bytes from what the branch holds of it.
type Make<'m, E> = dyn FnMut(&str, Option<&[u8]>) -> Result<Option<Vec<u8>>, E> + Send + 'm;

/// The marker Reef's pull request carries, by which the next run finds it.
const MARKER: &str = "reef-publish";

/// Publishes the files at `paths` of `repository` as `settings` say, each
/// as `make` makes it from what the branch holds, sending through `http` as
/// `account`: the login of the account the repository's token is of.
///
/// `make` is handed a file's path and its bytes, none where there is no
/// file, and answers what the file is to hold, or none to leave it be. Only
/// a file whose bytes change is committed, and each is written only at the
/// revision it was read at, so a file someone changed in between is refused
/// and not overwritten.
///
/// Straight onto the base ([`Onto::Commit`]), the files are read there and
/// committed there. With a pull request ([`Onto::Pull`]), they are read and
/// committed on `[publish] branch`, made from the base where it is not
/// there, and the pull request from it into the base is kept: the one
/// `account` opened before is brought up to date, and one is opened where
/// there is none. Nothing of it is done where the base holds it all
/// already, so `make` is asked of each file twice: as the base holds it, and
/// as the branch does. More than
/// [`MOST_CHANGED`](lunarlight_forge::MOST_CHANGED) files are committed that
/// many at a time.
///
/// # Errors
///
/// As [`PublishError`] says. What was committed before the error stays, and
/// a run after it commits the rest.
pub async fn publish<H, E>(
    http: &H,
    repository: &Repository,
    account: &str,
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
    if settings.into == Onto::Commit {
        let commits = write(http, repository, &base, title, paths, make).await?;
        return Ok(if commits.is_empty() {
            Published::Unchanged
        } else {
            Published::Committed {
                branch: base,
                commits,
            }
        });
    }
    // Where the base says it all, there is nothing a pull request is for: a
    // branch left from one that was merged is let be.
    if !changes(http, repository, &base, paths, make).await? {
        return Ok(Published::Unchanged);
    }
    let head = settings.branch.clone();
    if run(repository.branch(&head)?, http).await?.is_none() {
        let tip = run(repository.branch(&base)?, http).await?;
        let tip = tip.ok_or_else(|| PublishError::NoBase(Some(base.clone())))?;
        run(repository.create_branch(&head, tip.sha())?, http).await?;
    }
    let commits = write(http, repository, &head, title, paths, make).await?;
    let text = format!(
        "The translations Reef keeps, exported into their files.\n\n\
         A later `reef publish` brings `{head}` and this pull request up to date."
    );
    let pull = NewPull::new(title, &head, &base).body(&text);
    let keeping = repository.keep_pull(&pull, account, MARKER)?;
    match run(keeping, http).await {
        Ok(Some(Kept::Unchanged(_))) if commits.is_empty() => Ok(Published::Unchanged),
        Ok(Some(kept)) => Ok(Published::Pulled {
            branch: head,
            commits,
            opened: matches!(kept, Kept::Made(_)),
            url: kept.item().url().to_owned(),
        }),
        unkept => Err(PublishError::NoPull {
            branch: head,
            commits,
            error: unkept.err().map(Box::new),
        }),
    }
}

/// Whether `make` changes any of the files of `paths` on `branch`. It
/// writes none.
async fn changes<H, E>(
    http: &H,
    repository: &Repository,
    branch: &str,
    paths: &[String],
    make: &mut Make<'_, E>,
) -> Result<bool, PublishError<E>>
where
    H: Http + ?Sized,
{
    let mut changed = false;
    let mut look = |path: &str, there: Option<&[u8]>| {
        let wanted = make(path, there)?;
        changed |= wanted.is_some_and(|bytes| Some(bytes.as_slice()) != there);
        Ok(None)
    };
    write(http, repository, branch, "-", paths, &mut look).await?;
    Ok(changed)
}

/// Writes onto `branch` the files of `paths` whose bytes `make` changes,
/// committed as `title`, and answers each commit's sha.
async fn write<H, E>(
    http: &H,
    repository: &Repository,
    branch: &str,
    title: &str,
    paths: &[String],
    make: &mut Make<'_, E>,
) -> Result<Vec<String>, PublishError<E>>
where
    H: Http + ?Sized,
{
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let mut commits = Vec::new();
    for paths in paths.chunks(MOST_WRITTEN) {
        let wanted = |path: &str, there: Option<&[u8]>| {
            Ok(make(path, there)?.map_or(Wanted::Leave, Wanted::Hold))
        };
        let writing = repository.write_files(branch, paths, title, wanted)?;
        match run(writing, http).await {
            Ok(shas) => commits.extend(shas),
            Err(error) => {
                commits.extend_from_slice(error.commits());
                return Err(PublishError::Unwritten { error, commits });
            }
        }
    }
    Ok(commits)
}
