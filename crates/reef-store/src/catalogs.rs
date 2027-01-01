//! The files of a project's catalogs: which sheet is in which, read and
//! written through its format.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lunarlight_files::Below;
use reef_config::Config;
use reef_formats::{Change, Error, File, Format, Place, format, places};
use reef_model::{Catalog, CatalogFiles, Entry, FormatId, Key, Locale};
use reef_workflow::{Reads, Sheet};

use crate::Stored;
use crate::synced::Failure;

/// The most bytes of a catalog that are read, as a run reads them.
const MOST: u64 = 64 << 20;

/// The text of the file at `path`, or nothing where there is none.
pub(crate) async fn text<F: Reads>(files: &F, path: &str) -> Result<Option<String>, Failure> {
    let path = Below::new(path)?;
    let bytes = files.bytes(&path, MOST).await?;
    Ok(bytes.map(String::from_utf8).transpose()?)
}

/// A file of a project's catalogs, and the sheet in it: one of them, where
/// the file holds several languages.
#[derive(Clone)]
pub struct CatalogFile<'c> {
    /// The `[[catalog]]` it is of.
    pub files: &'c CatalogFiles,
    /// Its format.
    pub format: &'static dyn Format,
    /// Where it is.
    pub place: Place,
    /// The sheet.
    pub sheet: Sheet,
    /// The project's source language.
    pub source: &'c Locale,
}

/// A catalog in the source language, and the same catalog in each language
/// it is translated into, whose file need not be there yet.
#[derive(Clone)]
pub struct Family<'c> {
    /// It in the source language.
    pub source: CatalogFile<'c>,
    /// Its translations.
    pub translations: Vec<CatalogFile<'c>>,
    /// Each language it has no place for beside it.
    pub placeless: Vec<Locale>,
}

/// Every catalog of the project `config` configures, among the files at
/// `paths`, which are named from its root with `/` between the parts.
#[must_use]
pub fn catalogs<'c>(config: &'c Config, paths: &[String]) -> Vec<Family<'c>> {
    let project = &config.project;
    let source = &project.source;
    let mut found = Vec::new();
    // Two sources may lead to one translation, which is the first's.
    let mut seen: BTreeSet<Sheet> = BTreeSet::new();
    let readers = project.catalogs.iter();
    let readers = readers.filter_map(|files| Some((files, format(files.format)?)));
    for (files, format) in readers {
        let at = |place: Place, locale: &Locale| CatalogFile {
            files,
            format,
            sheet: Sheet {
                path: place.path.clone(),
                locale: locale.clone(),
            },
            place,
            source,
        };
        for place in places(project, files, paths) {
            if !same(&place.locale, source) {
                continue;
            }
            let mut family = Family {
                source: at(place.clone(), source),
                translations: Vec::new(),
                placeless: Vec::new(),
            };
            for locale in &project.locales {
                let path = place.translated(files, locale);
                let beside = path.and_then(|path| {
                    if path == place.path {
                        return Some(place.clone());
                    }
                    places(project, files, &[path]).into_iter().next()
                });
                match beside.map(|beside| at(beside, locale)) {
                    Some(file) if seen.insert(file.sheet.clone()) => family.translations.push(file),
                    Some(_) => {}
                    None => family.placeless.push(locale.clone()),
                }
            }
            found.push(family);
        }
    }
    found
}

/// The path of every file a sync, an import and an export of the project
/// `config` configures read, whose files are at `paths`, whether or not it is
/// there: each catalog in every language, what it is read with, and the state
/// sidecars beside them. A host whose files are far away reads them together
/// first ([`Ahead`](reef_workflow::Ahead)).
#[must_use]
pub fn read_by(config: &Config, paths: &[String]) -> Vec<String> {
    let mut read = BTreeSet::new();
    for family in catalogs(config, paths) {
        for file in std::iter::once(&family.source).chain(&family.translations) {
            read.extend(file.format.beside(&file.place));
            read.insert(file.sheet.path.clone());
        }
        let sheets = family.translations.iter().map(|file| &file.sheet);
        let sidecars = sheets.filter_map(|sheet| sheet.sidecar(&config.states.dir).ok());
        read.extend(sidecars.map(|path| path.as_str().to_owned()));
    }
    read.into_iter().collect()
}

impl Family<'_> {
    /// Reads from `files` what the format reads each of its files with, which
    /// is to be there before one of them is read or written.
    ///
    /// # Errors
    ///
    /// One of them cannot be read. One that is not there is left for the format
    /// to name.
    pub async fn beside<F: Reads>(&mut self, files: &F) -> Result<(), Unread> {
        for file in std::iter::once(&mut self.source).chain(&mut self.translations) {
            for path in file.format.beside(&file.place) {
                let read = text(files, &path).await;
                let read = read.map_err(|failure| Unread {
                    path: path.clone(),
                    why: failure.why,
                })?;
                if let Some(text) = read {
                    file.place.hold(path, text);
                }
            }
        }
        Ok(())
    }
}

/// A file that a catalog is read with cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    path: String,
    why: String,
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "it is read with `{}`: {}", self.path, self.why)
    }
}

impl std::error::Error for Unread {}

/// Whether two tags name the same language.
fn same(one: &Locale, other: &Locale) -> bool {
    one.canonical() == other.canonical()
}

/// What a file is to hold of one message, and it alone.
pub(crate) struct Wanted {
    pub(crate) key: Key,
    /// The message, or none to take it out.
    pub(crate) entry: Option<Entry>,
}

impl CatalogFile<'_> {
    /// The file, holding `text`.
    fn file<'f>(&'f self, text: &'f str) -> File<'f> {
        File {
            files: self.files,
            place: &self.place,
            source: self.source,
            text,
        }
    }

    /// The text a file of `translation`'s language starts from, this one
    /// being its source's, which holds `text`.
    #[must_use]
    pub fn start(&self, text: &str, translation: &Self) -> String {
        self.format
            .start(&self.file(text), &translation.sheet.locale)
    }

    /// The messages of the sheet in `text`, by key: the first of a key the
    /// file holds twice, as reconciling reads it.
    ///
    /// # Errors
    ///
    /// `text` is not in the format.
    pub fn read(&self, text: &str) -> Result<BTreeMap<Key, Entry>, Error> {
        let read = self.format.read(&self.file(text))?;
        Ok(entries(read, &self.sheet.locale))
    }

    /// `text` with each of `wanted` made, and every other byte as it was.
    ///
    /// Where the file keeps its source's text beside each translation, a new
    /// message comes after its source, which `source` holds.
    ///
    /// # Errors
    ///
    /// `text` is not in the format, or the format cannot write a message.
    pub(crate) fn write(
        &self,
        text: &str,
        wanted: &[Wanted],
        source: &Stored,
    ) -> Result<String, Error> {
        let locale = &self.sheet.locale;
        let mut sourced = BTreeSet::new();
        // The file of the source itself has no other source in it.
        let beside = self.files.format == FormatId::Xliff && !same(&self.place.locale, self.source);
        if beside {
            let read = self.format.read(&self.file(text))?;
            sourced.extend(entries(read, self.source).into_keys());
        }
        let mut changes = Vec::new();
        for Wanted { key, entry } in wanted {
            let Some(entry) = entry else {
                let (locale, key) = (locale.clone(), key.clone());
                changes.push(Change::Remove { locale, key });
                continue;
            };
            if beside
                && !sourced.contains(key)
                && let Some(held) = source.messages.get(key)
            {
                changes.push(Change::Put {
                    locale: self.source.clone(),
                    entry: held.entry(key.clone()),
                });
            }
            changes.push(Change::Put {
                locale: locale.clone(),
                entry: entry.clone(),
            });
        }
        if changes.is_empty() {
            return Ok(text.to_owned());
        }
        self.format.write(&self.file(text), &changes)
    }
}

/// The messages of `locale` among what a file `read` as, by key.
fn entries(read: Vec<Catalog>, locale: &Locale) -> BTreeMap<Key, Entry> {
    let mut entries = BTreeMap::new();
    let sheets = read.into_iter().filter(|one| same(&one.locale, locale));
    for entry in sheets.flat_map(|catalog| catalog.entries) {
        entries.entry(entry.key.clone()).or_insert(entry);
    }
    entries
}
