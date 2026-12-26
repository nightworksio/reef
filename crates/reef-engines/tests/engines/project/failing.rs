//! Files that refuse every write.

use lunarlight_files::{Below, Entry as Listed, Files, FilesError, FilesErrorKind, Kept, Place};
use lunarlight_testkit::FakeFiles;

use super::{below, files};
use crate::now;

/// Every call of the files port but a read, a write and a removal, as the
/// files in the field `$inner` answer it.
macro_rules! other_calls_of {
    ($inner:tt) => {
        fn create(
            &self,
            path: &Below,
            contents: Vec<u8>,
            kept: Kept,
        ) -> impl Future<Output = Result<bool, FilesError>> + Send {
            self.$inner.create(path, contents, kept)
        }

        fn rename(
            &self,
            from: &Below,
            to: &Below,
            kept: Kept,
        ) -> impl Future<Output = Result<bool, FilesError>> + Send {
            self.$inner.rename(from, to, kept)
        }

        fn exists(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
            self.$inner.exists(path)
        }

        fn make_directory(
            &self,
            path: &Below,
            kept: Kept,
        ) -> impl Future<Output = Result<bool, FilesError>> + Send {
            self.$inner.make_directory(path, kept)
        }

        fn list(
            &self,
            directory: Place<'_>,
            most: usize,
        ) -> impl Future<Output = Result<Option<Vec<Listed>>, FilesError>> + Send {
            self.$inner.list(directory, most)
        }

        fn modified(
            &self,
            path: &Below,
        ) -> impl Future<Output = Result<Option<std::time::SystemTime>, FilesError>> + Send {
            self.$inner.modified(path)
        }

        fn walk(
            &self,
            directory: Place<'_>,
            walk: lunarlight_files::Walk,
            after: &lunarlight_files::Cursor,
        ) -> impl Future<Output = Result<Option<lunarlight_files::Walked>, FilesError>> + Send {
            self.$inner.walk(directory, walk, after)
        }
    };
}

/// Files that read as their fake does, and refuse every write.
pub(super) struct FailingWrites(pub(super) FakeFiles);

impl Files for FailingWrites {
    fn read(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        self.0.read(path, most)
    }

    fn write(
        &self,
        path: &Below,
        _contents: Vec<u8>,
        _kept: Kept,
    ) -> impl Future<Output = Result<(), FilesError>> + Send {
        let refused = FilesError::new(FilesErrorKind::Refused, path, "Read-only file system");
        std::future::ready(Err(refused))
    }

    fn remove(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
        self.0.remove(path)
    }

    other_calls_of!(0);
}

#[test]
fn files_that_refuse_a_write_answer_every_other_call_as_their_fake_does() {
    let files = FailingWrites(files(&[("lang/en.json", "{}")]));
    let (en, nl) = (below("lang/en.json"), below("lang/nl.json"));
    let lang = below("lang");
    assert_eq!(now(files.create(&nl, Vec::new(), Kept::SHARED)), Ok(true));
    assert_eq!(now(files.remove(&nl)), Ok(true));
    assert_eq!(now(files.rename(&en, &nl, Kept::SHARED)), Ok(true));
    assert_eq!(now(files.exists(&en)), Ok(false));
    assert_eq!(now(files.make_directory(&lang, Kept::SHARED)), Ok(false));
    let listed = now(files.list(Place::from(&lang), 9)).unwrap().unwrap();
    assert_eq!(listed.len(), 1);
    let start = lunarlight_files::Cursor::start();
    let walked = now(files.walk(Place::from(&lang), lunarlight_files::Walk::deep(), &start));
    assert_eq!(walked.unwrap().unwrap().found().len(), 1);
    assert!(now(files.modified(&nl)).unwrap().is_some());
}
