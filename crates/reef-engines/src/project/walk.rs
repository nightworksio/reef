//! A project's catalogs, read as a run and a check both read them: each
//! catalog in the source language, and beside it the catalog of each language
//! it is translated into, with its state sidecar, reconciled into where each
//! translation stands.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use lunarlight_clock::Clock;
use lunarlight_files::Files;
use reef_config::Config;
use reef_formats::{File, Format, Library, Place, places};
use reef_model::{Catalog, CatalogFiles, Entry, Fingerprint, FormatId, Key, Locale};
use reef_workflow::{Flow, Kept, Reconcile, Reconciled, Sheet, Sidecar, StateTable, fingerprints};

use super::read::Reader;
use super::{Note, Project, UNPLACED, same, saying};

/// A catalog in the source language, and where it was read.
pub(super) struct Read<'p> {
    /// Which `[[catalog]]` it is of.
    pub(super) catalog: usize,
    pub(super) files: &'p CatalogFiles,
    pub(super) format: &'static dyn Format,
    pub(super) place: Place,
    /// Its file's text.
    pub(super) text: String,
    /// What it holds in the source language.
    pub(super) source: Catalog,
    /// The keys of that, in its order: where a new translation goes among those
    /// a file has.
    pub(super) order: Arc<[Key]>,
}

impl Read<'_> {
    /// What the library that shows each message holds a translation of it to.
    pub(super) fn libraries(&self, source: &Locale) -> BTreeMap<Key, Library> {
        let file = File {
            files: self.files,
            place: &self.place,
            source,
            text: &self.text,
        };
        // The file was read, so it reads.
        self.format.libraries(&file).unwrap_or_default()
    }
}

/// The catalog of one target language, as a walk found it.
pub(super) struct Opened {
    /// Its file's path.
    pub(super) path: String,
    pub(super) place: Place,
    /// Its file's text, or the text it starts from.
    pub(super) text: String,
    /// The keys its file has a source text for, where its format keeps one.
    pub(super) sourced: Option<BTreeSet<Key>>,
    /// Its translations: none of a file that is not there yet, whatever it
    /// starts from, nor of a text Reef copied from the source.
    pub(super) translated: Catalog,
}

/// A catalog in the source language and the catalog of one language it is
/// translated into, with where each translation stands, where its sidecar
/// could be read.
pub(super) struct Pair {
    /// Which of the walk's sources it translates.
    pub(super) source: usize,
    pub(super) locale: Locale,
    pub(super) opened: Opened,
    /// Where each translation stands: nothing where the sidecar that keeps
    /// it cannot be read, which a note says.
    pub(super) stood: Option<Stood>,
}

/// Where the translations of a pair stand, as its sidecar keeps them.
pub(super) struct Stood {
    /// The path of its state sidecar.
    pub(super) sidecar: String,
    /// What the sidecar keeps.
    pub(super) kept: Kept,
    /// Where each translation stands now.
    pub(super) reconciled: Reconciled,
    /// The keys whose translation is outdated: its source changed since.
    pub(super) outdated: BTreeSet<Key>,
}

/// What a walk says of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Noted {
    /// It was passed over: nothing of it was read.
    Passed,
    /// It is a catalog's sidecar, which cannot be read, so where the
    /// catalog's translations stand is not known.
    Unkept,
    /// A key of it is in conflict: two branches moved it apart.
    Conflict,
}

/// What a walk read, and what it passed over.
#[derive(Default)]
pub(super) struct Walk<'p> {
    pub(super) sources: Vec<Read<'p>>,
    pub(super) pairs: Vec<Pair>,
    /// What it says of each file, in the order it read them.
    pub(super) notes: Vec<(Note, Noted)>,
    /// The text each catalog that is not there yet starts from, by its path.
    pub(super) starts: BTreeMap<String, String>,
}

impl Walk<'_> {
    fn note(&mut self, path: &str, what: String, noted: Noted) {
        let note = Note {
            path: path.to_owned(),
            what,
        };
        // A file two catalogs name is passed over once.
        if !self.notes.iter().any(|(known, _)| *known == note) {
            self.notes.push((note, noted));
        }
    }

    /// Nothing, with a note that `path` was passed over, and `what` it is.
    fn noted<T>(&mut self, path: &str, what: String) -> Option<T> {
        self.note(path, what, Noted::Passed);
        None
    }

    /// What `result` holds; or nothing, and a note of why on `path`.
    fn unless<T>(&mut self, path: &str, result: Result<T, String>, noted: Noted) -> Option<T> {
        result.map_err(|what| self.note(path, what, noted)).ok()
    }
}

/// Every catalog of `project` in its source language, each with the catalog
/// of each of `targets` beside it, read through `reader` and reconciled at the
/// time `clock` tells. A key in conflict is noted.
pub(super) async fn walk<'p, F: Files>(
    project: &Project<'p, F>,
    targets: &[&Locale],
    reader: &mut Reader<'_, F>,
    clock: &impl Clock,
) -> Walk<'p> {
    let config = project.config;
    let source = &config.project.source;
    let mut walk = Walk::default();
    let catalogs = config.project.catalogs.iter().enumerate();
    let formats = catalogs.filter_map(|(index, files)| {
        reef_formats::format(files.format).map(|format| (index, files, format))
    });
    for (index, files, format) in formats {
        let found = places(&config.project, files, project.paths);
        for place in found
            .into_iter()
            .filter(|place| same(&place.locale, source))
        {
            let path = place.path.clone();
            let text = reader.catalog(&path).await;
            let Some(text) = walk.unless(&path, text, Noted::Passed) else {
                continue;
            };
            let place = reader.beside(format, place).await;
            let Some(place) = walk.unless(&path, place, Noted::Passed) else {
                continue;
            };
            let file = File {
                files,
                place: &place,
                source,
                text: &text,
            };
            let read = match format.read(&file) {
                Ok(read) => read,
                Err(error) => {
                    let what = format!("it cannot be read: {error}");
                    walk.note(&place.path, what, Noted::Passed);
                    continue;
                }
            };
            let sources = read.into_iter().filter(|read| same(&read.locale, source));
            // A file of every language that has nothing of the source's is
            // passed over.
            for catalog in sources.take(1) {
                let read = Read {
                    catalog: index,
                    files,
                    format,
                    place: place.clone(),
                    text: text.clone(),
                    order: catalog.entries.iter().map(|e| e.key.clone()).collect(),
                    source: catalog,
                };
                let at = walk.sources.len();
                for target in targets {
                    walk.pair(&read, at, target, config, reader, clock).await;
                }
                walk.sources.push(read);
            }
        }
    }
    walk
}

impl Walk<'_> {
    /// `read`, which is to be the walk's source at `at`, with the catalog of
    /// `locale` beside it, where that can be read, and where its translations
    /// stand, where its sidecar can be read.
    async fn pair<F: Files>(
        &mut self,
        read: &Read<'_>,
        at: usize,
        locale: &Locale,
        config: &Config,
        reader: &mut Reader<'_, F>,
        clock: &impl Clock,
    ) {
        let Some(mut opened) = self.open(read, locale, config, reader).await else {
            return;
        };
        let Some((sidecar, kept)) = self.kept(&opened, config, reader).await else {
            self.pairs.push(Pair {
                source: at,
                locale: locale.clone(),
                opened,
                stood: None,
            });
            return;
        };
        let flow = Flow::of(config, locale);
        let map = read.files.states.clone().or_else(|| read.format.states());
        let reconcile = Reconcile {
            flow,
            authority: config.states.authority(read.files.format),
            table: map.as_ref().map(|map| map as &dyn StateTable),
        };
        let fingerprints = fingerprints(&read.source);
        let known = uncopied(&mut opened.translated, &kept);
        let reconciled = reconcile.run(&opened.translated, &fingerprints, &known, clock);
        let changed = &flow.workflow().source_changed;
        let outdated = reconciled.standings.iter();
        let outdated = outdated.filter(|(_, standing)| standing.state == *changed);
        let outdated = outdated.map(|(key, _)| key.clone()).collect();
        // A key in conflict is said, translated or not: until someone
        // chooses, nothing of it is written.
        let mut notes = Vec::new();
        let mut seen = BTreeSet::new();
        for entry in &read.source.entries {
            let key = &entry.key;
            let blank = entry
                .message
                .variants
                .iter()
                .all(|variant| variant.text.is_empty());
            if blank || !seen.insert(key) {
                continue;
            }
            if let Some(conflict) = reconciled.conflicts.iter().find(|one| one.key() == key) {
                notes.push(conflict.to_string());
            }
        }
        for what in notes {
            self.note(&opened.path, what, Noted::Conflict);
        }
        self.pairs.push(Pair {
            source: at,
            locale: locale.clone(),
            opened,
            stood: Some(Stood {
                sidecar,
                kept,
                reconciled,
                outdated,
            }),
        });
    }

    /// The catalog of `locale` beside `read`, as its file has it, or as a new
    /// file starts. Nothing, and a note, where it has no place or cannot be
    /// read, or the walk has it already.
    async fn open<F: Files>(
        &mut self,
        read: &Read<'_>,
        locale: &Locale,
        config: &Config,
        reader: &mut Reader<'_, F>,
    ) -> Option<Opened> {
        let (files, format) = (read.files, read.format);
        let source = &config.project.source;
        let Some(path) = read.place.translated(files, locale) else {
            let what = format!("it has no place for `{locale}` beside it");
            return self.noted(&read.place.path, what);
        };
        if self
            .pairs
            .iter()
            .any(|pair| pair.opened.place.path == path && same(&pair.locale, locale))
        {
            return None;
        }
        let place = if path == read.place.path {
            Some(read.place.clone())
        } else {
            places(&config.project, files, std::slice::from_ref(&path))
                .into_iter()
                .next()
        };
        let unplaced = format!("its path is not one of `{}`", files.path);
        let place = self.unless(&path, place.ok_or(unplaced), Noted::Passed)?;
        let place = reader.beside(format, place).await;
        let place = self.unless(&path, place, Noted::Passed)?;
        let text = match reader.optional(&path).await {
            Ok(Some(text)) => text,
            Ok(None) => {
                let start = File {
                    files,
                    place: &read.place,
                    source,
                    text: &read.text,
                };
                let text = format.start(&start, locale);
                self.starts.insert(path.clone(), text.clone());
                text
            }
            Err(what) => return self.noted(&path, what),
        };
        let file = File {
            files,
            place: &place,
            source,
            text: &text,
        };
        let opened = match format.read(&file) {
            Ok(opened) => opened,
            Err(error) => return self.noted(&path, format!("it cannot be read: {error}")),
        };
        let keeps_sources = files.format == FormatId::Xliff && path != read.place.path;
        let sourced = keeps_sources.then(|| {
            let sources = opened.iter().filter(|opened| same(&opened.locale, source));
            sources
                .flat_map(|opened| opened.entries.iter().map(|entry| entry.key.clone()))
                .collect()
        });
        let namespace = read.source.namespace.clone();
        let mut translated = opened
            .into_iter()
            .find(|opened| same(&opened.locale, locale))
            .unwrap_or_else(|| Catalog {
                path: path.clone(),
                locale: locale.clone(),
                namespace,
                entries: Vec::new(),
            });
        // A document starts as a copy of its source, which translates nothing.
        if self.starts.contains_key(&path) {
            translated.entries.clear();
        }
        Some(Opened {
            path,
            place,
            text,
            sourced,
            translated,
        })
    }

    /// The path of the sidecar of `opened`, and what it keeps. Nothing, and a
    /// note that it is unkept, where it has no place or cannot be read.
    async fn kept<F: Files>(
        &mut self,
        opened: &Opened,
        config: &Config,
        reader: &mut Reader<'_, F>,
    ) -> Option<(String, Kept)> {
        let sheet = Sheet::of(&opened.translated);
        let path = sheet.sidecar(&config.states.dir).map_err(saying(UNPLACED));
        let path = self.unless(&opened.path, path, Noted::Unkept)?;
        let path = path.as_str().to_owned();
        let text = reader.optional(&path).await;
        let text = self.unless(&path, text, Noted::Unkept)?.unwrap_or_default();
        let parsed = Sidecar::parse(&text).map_err(|error| error.to_string());
        let parsed = self.unless(&path, parsed, Noted::Unkept)?;
        Some((path, parsed.kept()))
    }
}

/// What `kept` knows of translations, without the records of the texts Reef
/// copied from the source. A text that is still the one copied is taken out of
/// `translated`; one that is not was written by somebody since, whom no record
/// knows.
fn uncopied(translated: &mut Catalog, kept: &Kept) -> Kept {
    let mut known = kept.clone();
    known.standings.retain(|key, standing| {
        if !standing.is_copy() {
            return true;
        }
        let source = standing.fingerprint.as_ref();
        let is = |entry: &Entry| entry.key == *key && Some(&Fingerprint::of(entry)) == source;
        translated.entries.retain(|entry| !is(entry));
        false
    });
    known
}
