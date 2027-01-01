//! What a project is read through: its files one at a time, or those read
//! together before.

use std::collections::BTreeMap;
use std::future::Future;

use lunarlight_files::{Below, Files, FilesError};

/// What answers what a file of a project holds, and nothing else: whatever is
/// only read asks for this, and not for [`Files`], each of which is one.
pub trait Reads: Sync {
    /// What `path` holds, where it is a file of at most `most` bytes; nothing
    /// where it is not there.
    ///
    /// # Errors
    ///
    /// As [`Files::read`] is refused.
    fn bytes(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send;
}

impl<F: Files> Reads for F {
    fn bytes(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        self.read(path, most)
    }
}

/// The files of a project of which some were read before, as a host whose
/// files are far away reads many in one request: those are answered as they
/// were, and every other is read.
#[derive(Debug, Clone, Copy)]
pub struct Ahead<'h, F> {
    files: F,
    held: &'h BTreeMap<String, Option<Vec<u8>>>,
}

impl<'h, F> Ahead<'h, F> {
    /// `files`, of which those in `held` hold what it says, by their paths:
    /// none for one that is not there.
    pub const fn new(files: F, held: &'h BTreeMap<String, Option<Vec<u8>>>) -> Self {
        Self { files, held }
    }
}

impl<F: Files> Reads for Ahead<'_, F> {
    async fn bytes(&self, path: &Below, most: u64) -> Result<Option<Vec<u8>>, FilesError> {
        match self.held.get(path.as_str()) {
            Some(Some(held)) if u64::try_from(held.len()).is_ok_and(|held| held > most) => {
                Err(FilesError::too_large(path, most))
            }
            Some(held) => Ok(held.clone()),
            None => self.files.read(path, most).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use lunarlight_files::{FilesErrorKind, Kept};
    use lunarlight_testkit::{FakeFiles, answered};

    use super::*;

    #[test]
    fn what_was_read_before_is_answered_and_the_rest_is_read() {
        let files = FakeFiles::new();
        let below = |path: &str| Below::new(path).unwrap();
        for path in ["a", "b", "c"] {
            files.hold_file(&below(path), b"new", Kept::SHARED).unwrap();
        }
        let held = BTreeMap::from([
            ("a".to_owned(), Some(b"old".to_vec())),
            ("b".to_owned(), None),
        ]);
        let ahead = Ahead::new(&files, &held);
        let read = |path: &str, most| answered(ahead.bytes(&below(path), most)).unwrap();
        assert_eq!(read("a", 3), Ok(Some(b"old".to_vec())));
        assert_eq!(read("b", 3), Ok(None));
        assert_eq!(read("c", 3), Ok(Some(b"new".to_vec())));
        for path in ["a", "c"] {
            let refused = read(path, 2).unwrap_err();
            assert_eq!(refused.reason(), FilesErrorKind::TooLarge, "{path}");
        }
    }
}
