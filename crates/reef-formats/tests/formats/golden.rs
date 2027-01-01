//! The golden tests: real files, read and written, for every format.

// Real files are read from disk, and not built in, so that a whole project can
// be read too.
#![expect(
    clippy::disallowed_methods,
    clippy::print_stdout,
    reason = "a test reads its own files, and says how many"
)]

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, thread};

use reef_formats::{Change, Error, File, Format, Place, places};
use reef_model::{Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Project};

/// The languages files are looked for in.
const LOCALES: &str = "ar be bg ca cs da de el es et fa fi fr he hi hr hu id it ja ko lt lv nb nl \
    nn pl pt pt-BR pt-PT ro ru sk sl sq sr sr-Latn sv th tr uk uk-UA uz vi zh zh-CN zh-TW \
    zh-Hans zh-Hant";

/// What is added to a text or a key, and is in no file.
const MARK: &str = "Zqx";

/// Holds a format to its promises for each file of `catalog`, as `reef.toml`
/// would describe it, in `tests/corpus/` under the format's name.
///
/// - Writing a file unchanged gives the same bytes, and so does writing each
///   message as it was.
/// - Changing, adding or taking out one message leaves every other as it was.
///   Where the text of a changed one is in the file as it is, no byte outside
///   it changes. Taking out an added one gives the same bytes again. A file
///   that has only the messages its format knows, as a document has its
///   blocks, may refuse to add or take out one.
/// - A damaged file is an error, or is still written with the same bytes. It
///   never ends the process.
///
/// With `REEF_CORPUS` set to a directory, the same is asked of the files that
/// `catalog` leads to there.
///
/// The golden files are public. A project's own catalogs are held to the same
/// promises where they are, by [`elsewhere`], and none of them is copied here.
pub(crate) fn check(catalog: &CatalogFiles) {
    let files = directory(catalog, &corpus(catalog.format));
    assert!(files > 0, "there is no golden file");
    if let Some(project) = env::var_os("REEF_CORPUS") {
        let files = directory(catalog, Path::new(&project));
        println!("{}: {files} files of REEF_CORPUS", catalog.path);
    }
}

/// Where a format's golden files are.
fn corpus(format: FormatId) -> PathBuf {
    let name = serde_json::to_value(format).expect("a format has a name");
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus")
        .join(name.as_str().expect("it is a string"))
}

#[test]
fn every_format_has_golden_files() {
    for (format, _) in reef_formats::FORMATS {
        assert!(corpus(*format).is_dir(), "{format:?} has none");
    }
}

/// Holds a format to the promises of [`check`] for the files of each of
/// `catalogs` in the project that `REEF_CORPUS` names, as its `reef.toml`
/// would describe them. `just corpus <directory>` runs it.
///
/// The files are held to them side by side, and every one that fails is
/// named, not only the first.
pub(crate) fn elsewhere(catalogs: &[CatalogFiles]) {
    let Some(root) = env::var_os("REEF_CORPUS") else {
        panic!("REEF_CORPUS names no project: run `just corpus <directory>`");
    };
    let root = Path::new(&root);
    let mut files = Vec::new();
    list(root, &PathBuf::new(), &mut files);
    let mut failed = Vec::new();
    for catalog in catalogs {
        let places = places(&project(), catalog, &files);
        let next = AtomicUsize::new(0);
        let failures = Mutex::new(Vec::new());
        let workers = thread::available_parallelism().map_or(1, usize::from);
        thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    while let Some(place) = places.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let held =
                            panic::catch_unwind(AssertUnwindSafe(|| hold(catalog, root, place)));
                        if held.is_err() {
                            failures
                                .lock()
                                .expect("no worker ends")
                                .push(place.path.clone());
                        }
                    }
                });
            }
        });
        let mut failures = failures.into_inner().expect("no worker ended");
        println!(
            "{}: {} files of REEF_CORPUS, {} failed",
            catalog.path,
            places.len(),
            failures.len()
        );
        failed.append(&mut failures);
    }
    failed.sort();
    assert!(
        failed.is_empty(),
        "{} files failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// The project the golden files are read in.
fn project() -> Project {
    Project {
        source: "en".parse().expect("it is a tag"),
        locales: LOCALES
            .split_whitespace()
            .map(|locale| locale.parse().expect("it is a tag"))
            .collect(),
        catalogs: vec![],
        roots: vec![],
    }
}

/// How many files were held to it.
fn directory(catalog: &CatalogFiles, root: &Path) -> usize {
    let mut files = Vec::new();
    list(root, &PathBuf::new(), &mut files);
    let places = places(&project(), catalog, &files);
    for place in &places {
        hold(catalog, root, place);
    }
    places.len()
}

/// Holds the format of `catalog` to its promises for one file under `root`.
fn hold(catalog: &CatalogFiles, root: &Path, place: &Place) {
    let format = reef_formats::format(catalog.format).expect("the format is in FORMATS");
    let text = fs::read_to_string(root.join(&place.path)).expect("it is text");
    let source = "en".parse().expect("it is a tag");
    let mut place = place.clone();
    for path in format.beside(&place) {
        if let Ok(text) = fs::read_to_string(root.join(&path)) {
            place.hold(path, text);
        }
    }
    let golden = Golden {
        format,
        file: File {
            files: catalog,
            place: &place,
            source: &source,
            text: &text,
        },
    };
    golden.check();
}

fn list(root: &Path, directory: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(directory)).expect("the directory is there") {
        let entry = entry.expect("it can be read");
        let path = directory.join(entry.file_name());
        let name = path.to_str().expect("its name is text");
        let kind = entry.file_type().expect("it is something");
        if kind.is_file() {
            files.push(name.to_owned());
        } else if kind.is_dir()
            && !name.starts_with('.')
            && !name.contains("/.")
            && !name.ends_with("node_modules")
        {
            list(root, &path, files);
        }
    }
}

struct Golden<'f> {
    format: &'static dyn Format,
    file: File<'f>,
}

impl Golden<'_> {
    fn check(&self) {
        let text = self.file.text;
        let path = &self.file.place.path;
        let catalogs = self
            .read(text)
            .unwrap_or_else(|error| panic!("{path}: {error}"));
        self.damaged();
        if self.format.write(&self.file, &[]) == Err(Error::ReadOnly) {
            return;
        }
        assert_eq!(self.write(text, &[]), text, "{path}: unchanged");
        let messages: Vec<(&Locale, &Entry)> = catalogs
            .iter()
            .flat_map(|catalog| catalog.entries.iter().map(|entry| (&catalog.locale, entry)))
            .collect();
        let same: Vec<Change> = messages
            .iter()
            .map(|(locale, entry)| put(locale, entry))
            .collect();
        assert_eq!(
            self.write(text, &same),
            text,
            "{path}: every message as it was"
        );
        // Sixteen of a long file say as much as all of them.
        for (locale, entry) in messages.iter().step_by(messages.len() / 16 + 1) {
            self.message(&catalogs, locale, entry);
        }
    }

    fn message(&self, catalogs: &[Catalog], locale: &Locale, entry: &Entry) {
        let text = self.file.text;
        let at = format!("{}: {}", self.file.place.path, entry.key);
        // The catalogs, without this message or with another in its place.
        let with = |other: Option<&Entry>| -> Vec<Catalog> {
            let mut catalogs = catalogs.to_vec();
            for catalog in catalogs
                .iter_mut()
                .filter(|catalog| catalog.locale == *locale)
            {
                let entries = catalog.entries.iter();
                catalog.entries = entries
                    .filter_map(|found| {
                        if found.key == entry.key {
                            other
                        } else {
                            Some(found)
                        }
                    })
                    .cloned()
                    .collect();
            }
            catalogs
        };

        let mut changed = entry.clone();
        let variant = changed.message.variants.last_mut().expect("it has a text");
        let literal = text.contains(&variant.text);
        variant.text.push_str(MARK);
        let written = self.write(text, &[put(locale, &changed)]);
        assert_eq!(
            self.read(&written),
            Ok(with(Some(&changed))),
            "{at}: changed"
        );
        if literal {
            assert_eq!(written.replacen(MARK, "", 1), text, "{at}: changed");
        }

        match self.format.write(&self.file, &[remove(locale, &entry.key)]) {
            Err(Error::Refused { .. }) => {}
            written => {
                let written = written.expect("a message can be taken out");
                assert_eq!(self.read(&written), Ok(with(None)), "{at}: taken out");
            }
        }

        let mut added = entry.clone();
        added.key = Key::new(format!("{}{MARK}", entry.key));
        let written = match self.format.write(&self.file, &[put(locale, &added)]) {
            // Some files have only the messages their format knows.
            Err(Error::Refused { .. }) => return,
            written => written.expect("a message can be added"),
        };
        let mut found = self.read(&written).expect("it can be read back");
        let mut new = Vec::new();
        for catalog in &mut found {
            new.extend(
                catalog
                    .entries
                    .extract_if(.., |found| found.key == added.key),
            );
        }
        assert_eq!(
            (new, found.as_slice()),
            (vec![added.clone()], catalogs),
            "{at}: added"
        );
        let written = self.write(&written, &[remove(locale, &added.key)]);
        assert_eq!(written, text, "{at}: added and taken out");
    }

    /// Cuts the file off, and takes one character out, in up to 16 places.
    fn damaged(&self) {
        let text = self.file.text;
        let characters: Vec<(usize, char)> = text.char_indices().collect();
        for (at, character) in characters.iter().step_by(characters.len() / 16 + 1) {
            let (before, after) = text.split_at(*at);
            let without = before.to_owned() + &after[character.len_utf8()..];
            for damaged in [before, &without] {
                let readable = self.read(damaged).is_ok();
                let file = File {
                    text: damaged,
                    ..self.file
                };
                match self.format.write(&file, &[]) {
                    Ok(written) => assert_eq!(written, damaged),
                    Err(Error::ReadOnly) => {}
                    Err(error) => assert!(!readable, "it was read, but not written: {error}"),
                }
            }
        }
    }

    fn read(&self, text: &str) -> Result<Vec<Catalog>, Error> {
        self.format.read(&File { text, ..self.file })
    }

    fn write(&self, text: &str, changes: &[Change]) -> String {
        self.format
            .write(&File { text, ..self.file }, changes)
            .unwrap_or_else(|error| panic!("{}: {error}", self.file.place.path))
    }
}

fn put(locale: &Locale, entry: &Entry) -> Change {
    Change::Put {
        locale: locale.clone(),
        entry: entry.clone(),
    }
}

fn remove(locale: &Locale, key: &Key) -> Change {
    Change::Remove {
        locale: locale.clone(),
        key: key.clone(),
    }
}
