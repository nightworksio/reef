//! Edits made at once, their files written all or none.

use lunarlight_files::{Entry as Listed, Place};

use super::*;

#[test]
fn edits_of_one_catalog_are_written_together() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let edits = [
        written("Bye", "Doei", None),
        written("Paid on :date", "Betaald op :date", None),
    ];
    let made = edited(&config, &files, &person(&["translator"]), &edits);
    assert_eq!(made.edits, [written_in("reviewed"), written_in("reviewed")]);
    assert_eq!(
        paths(&made),
        [".reef/memory/en-nl.jsonl", SIDECAR, "lang/nl.json"]
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        // New keys come after those there, in the order they were written.
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Doei\",\n    \"Paid on :date\": \"Betaald op :date\"\n}\n"
    );
}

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
    };
}

/// Files that hold what `files` holds, and refuse to write `refused`.
struct Refusing<'f> {
    files: &'f FakeFiles,
    refused: &'static str,
}

impl Files for Refusing<'_> {
    fn read(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        self.files.read(path, most)
    }

    fn write(
        &self,
        path: &Below,
        contents: Vec<u8>,
        kept: Kept,
    ) -> impl Future<Output = Result<(), FilesError>> + Send {
        let refused = (path.as_str() == self.refused)
            .then(|| FilesError::new(FilesErrorKind::Refused, path, "read-only"));
        let written = refused.map_or_else(|| now(self.files.write(path, contents, kept)), Err);
        std::future::ready(written)
    }

    fn remove(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
        self.files.remove(path)
    }

    other_calls_of!(files);
}

#[test]
fn files_that_refuse_one_write_answer_every_other_call_as_their_fake_does() {
    let fake = files(&[("lang/en.json", ENGLISH)]);
    let files = Refusing {
        files: &fake,
        refused: "",
    };
    let below = |path: &str| Below::new(path).unwrap();
    let (en, nl, lang) = (below("lang/en.json"), below("lang/nl.json"), below("lang"));
    assert_eq!(now(files.create(&nl, Vec::new(), Kept::SHARED)), Ok(true));
    assert_eq!(now(files.remove(&nl)), Ok(true));
    assert_eq!(now(files.rename(&en, &nl, Kept::SHARED)), Ok(true));
    assert_eq!(now(files.exists(&en)), Ok(false));
    assert_eq!(now(files.make_directory(&lang, Kept::SHARED)), Ok(false));
    let listed = now(files.list(Place::from(&lang), 9)).unwrap().unwrap();
    assert_eq!(listed.len(), 1);
    assert!(now(files.modified(&nl)).unwrap().is_some());
}

#[test]
fn of_two_edits_that_read_the_same_the_first_written_wins_and_the_other_writes_nothing() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let ana = made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    let bo = made(
        &config,
        &files,
        &named("bo", &["translator"]),
        &[written("Bye", "Dag", None)],
    );
    assert_eq!(now(commit(&files, &bo.files)), Ok(()));
    assert_eq!(
        now(commit(&files, &ana.files)),
        Err(Uncommitted::Changed(".reef/memory/en-nl.jsonl".to_owned()))
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Dag\"\n}\n"
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        line("Bye", "reviewed", "person:bo", Some("Dag"))
    );
}

#[test]
fn a_record_that_cannot_be_written_leaves_its_catalog_and_the_memory_as_they_were() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let made = made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    let refusing = Refusing {
        files: &files,
        refused: SIDECAR,
    };
    assert_eq!(
        now(commit(&refusing, &made.files)),
        Err(Uncommitted::Unwritten {
            path: SIDECAR.to_owned(),
            why: format!("it cannot be written: {SIDECAR}: the platform refused: read-only"),
        })
    );
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    assert_eq!(text(&files, SIDECAR), None);
    // The memory was written first, and is taken back.
    assert_eq!(text(&files, ".reef/memory/en-nl.jsonl"), None);
    // A memory that was there is put back as it was.
    let memory = r#"{"source":"Hello","target":"Hallo","key":"Hello","origin":"human:ana","state":"reviewed","at":"2026-12-01T00:00:00Z"}
"#;
    let files = self::files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (".reef/memory/en-nl.jsonl", memory),
    ]);
    let made = self::made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    let refusing = Refusing {
        files: &files,
        refused: "lang/nl.json",
    };
    let refused = now(commit(&refusing, &made.files));
    assert!(
        matches!(refused, Err(Uncommitted::Unwritten { .. })),
        "{refused:?}"
    );
    assert_eq!(text(&files, ".reef/memory/en-nl.jsonl").unwrap(), memory);
    assert_eq!(text(&files, SIDECAR), None);
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    // A path that leads out of the project is no file to write.
    let outside = [crate::project::Written {
        path: "../x".to_owned(),
        before: None,
        after: Vec::new(),
    }];
    assert_eq!(
        now(commit(&files, &outside)),
        Err(Uncommitted::Changed("../x".to_owned()))
    );
}
