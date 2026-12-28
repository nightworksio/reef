//! What the engines answered before, kept in the project so that nothing is
//! paid for twice.

use lunarlight_files::{Below, Files};

use super::finish::{Written, appended};
use super::{Instead, saying};
use crate::cache::Jsonl;

/// Where the engines' answers are kept, from the project's root.
pub const CACHE: &str = ".reef/cache/engines.jsonl";

/// The most bytes of the cache that are read.
const MOST: u64 = 256 << 20;

/// The engines' answers a project keeps, as a run reads them and adds to them.
#[derive(Debug)]
pub struct Answers {
    before: Option<Vec<u8>>,
    cache: Jsonl,
}

impl Answers {
    /// The answers `files` keep: none where there is no cache yet.
    ///
    /// # Errors
    ///
    /// Why the cache cannot be read, or which line of it is no answer.
    pub async fn read<F: Files>(files: &F) -> Result<Self, String> {
        Self::read_over(files, &Instead::new()).await
    }

    /// The answers `files` keep, where `instead` does not hold others in
    /// their place.
    ///
    /// # Errors
    ///
    /// As [`read`](Self::read) says.
    pub async fn read_over<F: Files>(files: &F, instead: &Instead) -> Result<Self, String> {
        let before = if let Some(held) = instead.get(CACHE) {
            held.clone()
        } else {
            let path = Below::new(CACHE).map_err(saying(CACHE))?;
            files.read(&path, MOST).await.map_err(saying(CACHE))?
        };
        let text = before
            .as_deref()
            .map(String::from_utf8_lossy)
            .unwrap_or_default();
        let cache = Jsonl::read(&text).map_err(saying(CACHE))?;
        Ok(Self { before, cache })
    }

    /// The cache a [`Run`](crate::Run) asks first, and adds to.
    #[must_use]
    pub const fn cache(&self) -> &Jsonl {
        &self.cache
    }

    /// The cache's file with what a run added to it at its end, where it
    /// added anything.
    #[must_use]
    pub fn added(self) -> Option<Written> {
        let fresh = self.cache.fresh();
        (!fresh.is_empty()).then(|| appended(CACHE, self.before, &fresh))
    }
}

#[cfg(test)]
mod tests;
