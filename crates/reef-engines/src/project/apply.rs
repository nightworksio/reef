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
        if let Err(why) = one(files, file).await {
            left.push((file.path.clone(), why));
        }
    }
    left
}

/// Writes `file`, where it is still what was read.
async fn one<F: Files>(files: &F, file: &Written) -> Result<(), String> {
    let now = bytes(files, &file.path).await?;
    if now != file.before {
        return Err("it changed since it was read, and is left as it is now".to_owned());
    }
    let path = Below::new(&file.path).map_err(saying(PLACELESS))?;
    files
        .write(&path, file.after.clone(), Kept::SHARED)
        .await
        .map_err(saying("it cannot be written"))
}
