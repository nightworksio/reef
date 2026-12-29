//! Writing what a run came to, each file only where it is still what was
//! read.

use lunarlight_files::{Below, Files, Kept};

use super::finish::Written;
use super::read::bytes;
use super::{PLACELESS, saying};

/// Writes each of `written` through `files`, where it still holds what it
/// held when it was read, and answers each that was not written, with why.
///
/// A file someone changed in between, or made where there was none, is left
/// as it is: their change is never overwritten unseen. The check and the
/// write are as close as the port lets them be; one process writes a
/// checkout at a time.
pub async fn apply<F: Files>(files: &F, written: &[Written]) -> Vec<(String, String)> {
    let mut left = Vec::new();
    for file in written {
        let (before, after) = (file.before.as_ref(), Some(&file.after));
        if let Err(why) = replaced(files, &file.path, before, after).await {
            left.push((file.path.clone(), why));
        }
    }
    left
}

/// The file at `path` made to hold `after`, or removed for none, where it is
/// still what was read, `before`.
pub(super) async fn replaced<F: Files>(
    files: &F,
    path: &str,
    before: Option<&Vec<u8>>,
    after: Option<&Vec<u8>>,
) -> Result<(), String> {
    let now = bytes(files, path).await?;
    if now.as_ref() != before {
        return Err("it changed since it was read, and is left as it is now".to_owned());
    }
    put(files, path, after).await
}

/// Why what an edit made was not written: nothing of it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uncommitted {
    /// The file at this path changed since the edit read it, or cannot be
    /// read: the edit is of what is no longer there.
    Changed(String),
    /// The file at this path could not be written, for this reason, and the
    /// files written before it were put back as they were.
    Unwritten {
        /// The file.
        path: String,
        /// Why.
        why: String,
    },
}

/// Writes every one of `written` through `files`, or none: each is checked
/// to be what was read before any is written, and where a write is refused
/// those written before it are put back, so that a catalog is never left
/// without its record, or the other way round.
///
/// One writer at a time is the caller's to see to: the check and the
/// writes are as close as the port lets them be.
///
/// # Errors
///
/// [`Uncommitted`]: a file changed since, or one could not be written.
pub async fn commit<F: Files>(files: &F, written: &[Written]) -> Result<(), Uncommitted> {
    for file in written {
        let now = bytes(files, &file.path).await;
        if now.as_ref().ok() != Some(&file.before) {
            return Err(Uncommitted::Changed(file.path.clone()));
        }
    }
    for (at, file) in written.iter().enumerate() {
        if let Err(why) = put(files, &file.path, Some(&file.after)).await {
            for undone in written.iter().take(at).rev() {
                // A file that cannot be put back is as the write left it;
                // the refusal says which write failed.
                let _ = put(files, &undone.path, undone.before.as_ref()).await;
            }
            let path = file.path.clone();
            return Err(Uncommitted::Unwritten { path, why });
        }
    }
    Ok(())
}

/// The file at `path` made to hold `bytes`, or removed for none.
pub(super) async fn put<F: Files>(
    files: &F,
    path: &str,
    bytes: Option<&Vec<u8>>,
) -> Result<(), String> {
    let path = Below::new(path).map_err(saying(PLACELESS))?;
    match bytes {
        Some(bytes) => files.write(&path, bytes.clone(), Kept::SHARED).await,
        None => files.remove(&path).await.map(|_| ()),
    }
    .map_err(saying("it cannot be written"))
}
