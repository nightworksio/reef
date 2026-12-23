//! A project translated end to end: what `reef translate` does, without the
//! files, the network or the time of any one host.
//!
//! - [`plan`] reads what a run needs through the `Files` port: every catalog
//!   of every `[[catalog]]` in the source language, the catalog of each
//!   language it is translated into, their state sidecars, the glossary, the
//!   style guides and the memory. It answers a [`Plan`]: a [`Job`] for each
//!   message to translate, prepared with the context each engine of its route
//!   is given, every text through the redactor.
//! - [`Run::translate`](crate::Run::translate) asks the engines.
//! - [`Plan::finish`] makes files of what came of it: each catalog with the
//!   translations that passed the checks written in and every other byte as
//!   it was, each sidecar with where those translations now stand, and the
//!   memory with the lines it learned. It writes nothing:
//!   [`Translated::files`] says what each file was and is to be.
//! - [`apply`] writes them, each only where it is still what was read, so a
//!   file someone changed in between is never overwritten unseen.
//!
//! A message is translated where its language has none, and, where
//! [`Asked::outdated`] says so, where its source changed since. A key in
//! conflict is left as it is. What failed the checks, what people were asked
//! for, what the budget did not reach and what the workflow refused are
//! reported in [`Translated::messages`], and never written.

mod apply;
mod finish;
mod read;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lunarlight_clock::Clock;
use lunarlight_files::Files;
use lunarlight_redact::Redactor;
use reef_config::{Config, PerLocale, Proposer};
use reef_context::{Code, Material, Subject};
use reef_formats::{File, Format, Limit, Place, places};
use reef_memory::{Glossary, Memory, StyleGuide};
use reef_model::{Catalog, CatalogFiles, ContextLevel, Entry, Fingerprint, FormatId, Key, Locale};
use reef_workflow::{Flow, Kept, Reconcile, Sheet, Sidecar, Standing, StateTable, fingerprints};

pub use apply::apply;
pub use finish::{Came, Reported, Translated, Written, appended};

use crate::chain::{Job, MEMORY, prepare};
use read::Reader;

/// Where the memory of each pair of languages is kept, from the project's
/// root.
pub const MEMORY_DIR: &str = ".reef/memory";

/// Where the style guide of each language is kept, from the project's root.
pub const STYLE_DIR: &str = ".reef/style";

/// What a run is asked beside what `reef.toml` says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    /// The languages to translate into, or every language of the project.
    pub locales: Vec<Locale>,
    /// The only one asked, by its id: an engine's, `tm-exact` or `human`.
    /// Without one, each language's route is followed.
    pub engine: Option<String>,
    /// The level of context every language is given, no more than an
    /// engine's own most. Without one, as `[context]` says.
    pub level: Option<ContextLevel>,
    /// Whether a translation whose source changed since is translated again.
    /// Without it, only what is missing is, and an outdated translation waits
    /// for a person, who may need no more than its old text.
    pub outdated: bool,
}

impl Asked {
    /// `config` as this run reads it: with the one engine asked for as every
    /// route, and the level asked for in every language.
    ///
    /// # Errors
    ///
    /// A language the project is not translated into, or an engine
    /// `reef.toml` does not name, with what to write instead.
    pub fn narrow(&self, config: &Config) -> Result<Config, String> {
        let mut config = config.clone();
        for locale in &self.locales {
            if !config
                .project
                .locales
                .iter()
                .any(|known| same(known, locale))
            {
                return Err(format!(
                    "`{locale}` is not a language the project is translated into; \
                     add it to `locales` in reef.toml, or name one of them"
                ));
            }
        }
        if let Some(engine) = &self.engine {
            let proposer = match engine.as_str() {
                MEMORY => Proposer::Memory,
                "human" => Proposer::Human,
                id if config.engines.contains_key(id) => Proposer::Engine(id.to_owned()),
                id => {
                    return Err(format!(
                        "reef.toml has no engine `{id}`; name the `id` of one of its \
                         `[[engine]]`s, `tm-exact` or `human`"
                    ));
                }
            };
            config.route = PerLocale {
                default: vec![proposer],
                locales: BTreeMap::new(),
            };
        }
        if let Some(level) = self.level {
            config.context.levels = PerLocale {
                default: level,
                locales: BTreeMap::new(),
            };
        }
        Ok(config)
    }

    /// Whether `locale` is one to translate into.
    fn wants(&self, locale: &Locale) -> bool {
        self.locales.is_empty() || self.locales.iter().any(|asked| same(asked, locale))
    }
}

/// Whether two tags name the same language.
fn same(one: &Locale, other: &Locale) -> bool {
    one.canonical() == other.canonical()
}

/// The project a run reads.
#[derive(Clone, Copy)]
pub struct Project<'p, F> {
    /// Its configuration, as [`Asked::narrow`] made it.
    pub config: &'p Config,
    /// Its files, rooted at its root.
    pub files: &'p F,
    /// The path of every file of it, from its root, with `/` between the
    /// parts: where its catalogs are looked for.
    pub paths: &'p [String],
    /// Where its code uses each key, for the context of level 2, where the
    /// project was scanned.
    pub code: Option<&'p dyn Code>,
}

/// A file a run needs and cannot read, which stops it before anything is
/// asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// The file, from the project's root.
    pub path: String,
    /// Why, with the line where there is one.
    pub what: String,
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.what)
    }
}

impl std::error::Error for Unread {}

/// Something a run passed over, and why: a file it cannot read or has no
/// place for, or a key in conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The file it is about, from the project's root.
    pub path: String,
    /// What was passed over, and why.
    pub what: String,
}

/// A message a plan asks a translation of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asking<'p> {
    /// The catalog file its translation goes in.
    pub path: &'p str,
    /// The language.
    pub locale: &'p Locale,
    /// Its key.
    pub key: &'p Key,
}

/// One catalog in one language a translation goes into.
#[derive(Debug, Clone)]
struct Target {
    /// Which `[[catalog]]` it is of.
    catalog: usize,
    format: FormatId,
    /// Where its file is.
    place: Place,
    /// Its language.
    locale: Locale,
    /// The path of its state sidecar.
    sidecar: String,
    /// The keys its file has a source text for, where its format keeps the
    /// source beside each translation and a translation needs its source
    /// put first: XLIFF's.
    sourced: Option<BTreeSet<Key>>,
}

/// A message to translate, and what its translation is written as.
#[derive(Debug, Clone)]
struct Pending {
    target: usize,
    /// The message in the source language.
    entry: Entry,
    /// Its translation as the catalog has it now, where it has one.
    existing: Option<Entry>,
    /// Where its translation stands now.
    from: Standing,
    /// What the sidecar holds for it, as the write names it.
    was: Vec<Standing>,
    /// Its source's fingerprint.
    fingerprint: Fingerprint,
    /// How long the place it goes may hold, where its format says.
    limit: Option<Limit>,
}

/// The memory of one pair of languages, and its file.
#[derive(Debug)]
struct Remembered {
    path: String,
    before: Option<Vec<u8>>,
    memory: Memory,
}

/// What a run will ask, and what it read to know it.
#[derive(Debug)]
pub struct Plan {
    jobs: Vec<Job>,
    pending: Vec<Pending>,
    targets: Vec<Target>,
    /// Each catalog and sidecar as it was read, by its path: nothing for a
    /// file that is not there yet.
    texts: BTreeMap<String, Option<String>>,
    /// The text each catalog that is not there yet starts from, by its path.
    starts: BTreeMap<String, String>,
    memories: BTreeMap<Locale, Remembered>,
    notes: Vec<Note>,
}

impl Plan {
    /// A job for each message to translate, for
    /// [`Run::translate`](crate::Run::translate).
    #[must_use]
    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    /// Each message to translate, in the order of the jobs.
    pub fn asking(&self) -> impl Iterator<Item = Asking<'_>> {
        self.pending.iter().filter_map(|pending| {
            let target = self.targets.get(pending.target)?;
            Some(Asking {
                path: &target.place.path,
                locale: &target.locale,
                key: &pending.entry.key,
            })
        })
    }

    /// What was passed over while reading, and why.
    #[must_use]
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }
}

/// What a run of `project` will ask for, as `asked` narrows it, with every
/// text an engine is sent through `redactor`, reconciled at the time `clock`
/// tells.
///
/// # Errors
///
/// The glossary, a style guide or a memory that cannot be read: a run
/// without them would translate otherwise than the project says, and a
/// memory with a broken line would lose it at the next write.
pub async fn plan<F: Files>(
    project: &Project<'_, F>,
    asked: &Asked,
    redactor: &Redactor,
    clock: &impl Clock,
) -> Result<Plan, Unread> {
    let config = project.config;
    let source = &config.project.source;
    let targets: Vec<&Locale> = config
        .project
        .locales
        .iter()
        .filter(|locale| asked.wants(locale))
        .collect();
    let mut reader = Reader::new(project.files);
    let material = reader.material(config, &targets).await?;
    let mut plan = Plan {
        jobs: Vec::new(),
        pending: Vec::new(),
        targets: Vec::new(),
        texts: BTreeMap::new(),
        starts: BTreeMap::new(),
        memories: BTreeMap::new(),
        notes: Vec::new(),
    };
    let catalogs = config.project.catalogs.iter().enumerate();
    let formats = catalogs.filter_map(|(index, files)| {
        reef_formats::format(files.format).map(|format| (index, files, format))
    });
    for (index, files, format) in formats {
        let found = places(&config.project, files, project.paths);
        for place in found.iter().filter(|place| same(&place.locale, source)) {
            let Some(text) = reader.catalog(&place.path, &mut plan.notes).await else {
                continue;
            };
            let file = File {
                files,
                place,
                source,
                text: &text,
            };
            let read = match format.read(&file) {
                Ok(read) => read,
                Err(error) => {
                    plan.note(&place.path, format!("it cannot be read: {error}"));
                    continue;
                }
            };
            for catalog in read
                .iter()
                .filter(|read| same(&read.locale, source))
                .take(1)
            {
                let sourced = Sourced {
                    catalog: index,
                    files,
                    format,
                    place,
                    text: &text,
                    source: catalog,
                };
                for target in &targets {
                    let context = Context {
                        project,
                        asked,
                        material: material.of(target, project.code),
                        redactor,
                        clock,
                    };
                    sourced
                        .plan_into(target, &context, &mut reader, &mut plan)
                        .await;
                }
            }
        }
    }
    plan.texts.extend(reader.texts);
    plan.memories = material.memories;
    Ok(plan)
}

impl Plan {
    fn note(&mut self, path: &str, what: String) {
        let note = Note {
            path: path.to_owned(),
            what,
        };
        // A file two catalogs name is passed over once.
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    /// Nothing, with a note that `path` was passed over, and `what` it is.
    fn noted<T>(&mut self, path: &str, what: String) -> Option<T> {
        self.note(path, what);
        None
    }

    /// What `result` holds; or nothing, and a note of why on `path`.
    fn unless<T>(&mut self, path: &str, result: Result<T, String>) -> Option<T> {
        result.map_err(|what| self.note(path, what)).ok()
    }
}

/// What is said of an `error`, after `what`.
fn saying<E: fmt::Display>(what: &'static str) -> impl FnOnce(E) -> String {
    move |error| format!("{what}: {error}")
}

/// What every message of a plan is prepared with.
struct Context<'c, F, C> {
    project: &'c Project<'c, F>,
    asked: &'c Asked,
    material: Material<'c>,
    redactor: &'c Redactor,
    clock: &'c C,
}

/// A catalog in the source language, and where it was read.
struct Sourced<'f> {
    catalog: usize,
    files: &'f CatalogFiles,
    format: &'static dyn Format,
    place: &'f Place,
    text: &'f str,
    source: &'f Catalog,
}

/// The catalog of one target language, as a plan found it.
struct Opened {
    /// Its file's path.
    path: String,
    place: Place,
    /// Its file's text, or the text it starts from.
    text: String,
    /// The keys its file has a source text for, where its format keeps one.
    sourced: Option<BTreeSet<Key>>,
    /// Its translations.
    translated: Catalog,
}

impl Sourced<'_> {
    /// Plans the translation of this catalog into `locale`.
    async fn plan_into<F: Files, C: Clock>(
        &self,
        locale: &Locale,
        context: &Context<'_, F, C>,
        reader: &mut Reader<'_, F>,
        plan: &mut Plan,
    ) {
        let config = context.project.config;
        let Some(opened) = self.open(locale, config, reader, plan).await else {
            return;
        };
        let Some((sidecar, kept)) = kept(&opened, config, reader, plan).await else {
            return;
        };
        let flow = Flow::of(config, locale);
        let map = self.files.states.clone().or_else(|| self.format.states());
        let reconcile = Reconcile {
            flow,
            authority: config.states.authority(self.files.format),
            table: map.as_ref().map(|map| map as &dyn StateTable),
        };
        let fingerprints = fingerprints(self.source);
        let reconciled = reconcile.run(&opened.translated, &fingerprints, &kept, context.clock);
        let target = plan.targets.len();
        plan.targets.push(Target {
            catalog: self.catalog,
            format: self.files.format,
            place: opened.place.clone(),
            locale: locale.clone(),
            sidecar,
            sourced: opened.sourced.clone(),
        });
        let changed = &flow.workflow().source_changed;
        let mut seen = BTreeSet::new();
        for entry in &self.source.entries {
            let key = &entry.key;
            let blank = entry
                .message
                .variants
                .iter()
                .all(|variant| variant.text.is_empty());
            if blank || !seen.insert(key) {
                continue;
            }
            // A key in conflict is said, translated or not: until someone
            // chooses, nothing of it is written.
            if let Some(conflict) = reconciled.conflicts.iter().find(|one| one.key() == key) {
                let what = format!("{conflict}; it is left as it is until then");
                plan.note(&opened.path, what);
                continue;
            }
            let existing = opened.translated.entries.iter().find(|has| has.key == *key);
            let standing = reconciled.standings.get(key);
            let outdated = standing.is_some_and(|standing| standing.state == *changed);
            if existing.is_some() && !(context.asked.outdated && outdated) {
                continue;
            }
            let file = File {
                files: self.files,
                place: &opened.place,
                source: &config.project.source,
                text: &opened.text,
            };
            let limit = self.format.limit(&file, key);
            let subject = Subject {
                catalog: self.source,
                format: self.files.format,
                entry,
                target: locale,
                translations: Some(&opened.translated),
                max_length: limit.map(|limit| u32::try_from(limit.most).unwrap_or(u32::MAX)),
            };
            plan.jobs.push(prepare(
                &subject,
                &context.material,
                config,
                context.redactor,
            ));
            plan.pending.push(Pending {
                target,
                entry: entry.clone(),
                existing: existing.cloned(),
                from: standing.cloned().unwrap_or_else(Standing::missing),
                was: kept.of(key).to_vec(),
                fingerprint: Fingerprint::of(entry),
                limit,
            });
        }
    }

    /// The catalog of `locale` beside this one, as its file has it, or as a
    /// new file starts. Nothing, and a note, where it has no place or cannot
    /// be read, or a plan has it already.
    async fn open<F: Files>(
        &self,
        locale: &Locale,
        config: &Config,
        reader: &mut Reader<'_, F>,
        plan: &mut Plan,
    ) -> Option<Opened> {
        let files = self.files;
        let source = &config.project.source;
        let Some(path) = self.place.translated(files, locale) else {
            let what = format!("it has no place for `{locale}` beside it");
            return plan.noted(&self.place.path, what);
        };
        if plan
            .targets
            .iter()
            .any(|target| target.place.path == path && same(&target.locale, locale))
        {
            return None;
        }
        let place = if path == self.place.path {
            Some(self.place.clone())
        } else {
            places(&config.project, files, std::slice::from_ref(&path))
                .into_iter()
                .next()
        };
        let unplaced = format!("its path is not one of `{}`", files.path);
        let place = plan.unless(&path, place.ok_or(unplaced))?;
        let text = match reader.optional(&path).await {
            Ok(Some(text)) => text,
            Ok(None) => {
                let start = File {
                    files,
                    place: self.place,
                    source,
                    text: self.text,
                };
                let text = self.format.start(&start, locale);
                plan.starts.insert(path.clone(), text.clone());
                text
            }
            Err(what) => {
                plan.note(&path, what);
                return None;
            }
        };
        let file = File {
            files,
            place: &place,
            source,
            text: &text,
        };
        let read = match self.format.read(&file) {
            Ok(read) => read,
            Err(error) => {
                plan.note(&path, format!("it cannot be read: {error}"));
                return None;
            }
        };
        let sourced = (self.format_keeps_sources() && path != self.place.path).then(|| {
            let sources = read.iter().filter(|read| same(&read.locale, source));
            sources
                .flat_map(|read| read.entries.iter().map(|entry| entry.key.clone()))
                .collect()
        });
        let translated = read
            .into_iter()
            .find(|read| same(&read.locale, locale))
            .unwrap_or_else(|| Catalog {
                path: path.clone(),
                locale: locale.clone(),
                namespace: self.source.namespace.clone(),
                entries: Vec::new(),
            });
        Some(Opened {
            path,
            place,
            text,
            sourced,
            translated,
        })
    }

    /// Whether a file of this format keeps each source text beside its
    /// translation, and takes a translation only once its source is there.
    fn format_keeps_sources(&self) -> bool {
        self.files.format == FormatId::Xliff
    }
}

/// The path of the sidecar of `opened`, and what it keeps. Nothing, and a
/// note, where it has no place or cannot be read.
async fn kept<F: Files>(
    opened: &Opened,
    config: &Config,
    reader: &mut Reader<'_, F>,
    plan: &mut Plan,
) -> Option<(String, Kept)> {
    let sheet = Sheet::of(&opened.translated);
    let path = sheet.sidecar(&config.states.dir).map_err(saying(UNPLACED));
    let path = plan.unless(&opened.path, path)?.as_str().to_owned();
    let text = reader.optional(&path).await;
    let text = plan.unless(&path, text)?.unwrap_or_default();
    let parsed = Sidecar::parse(&text).map_err(|error| error.to_string());
    let parsed = plan.unless(&path, parsed)?;
    Some((path, parsed.kept()))
}

/// Why a file whose path no files port takes is passed over.
const PLACELESS: &str = "it has no place in the project";

/// Why a file's states cannot be kept where its sidecar has no path.
const UNPLACED: &str = "the record of its states has no place in the project";

/// What a plan gathers for every language before its catalogs.
struct Gathered {
    glossary: Option<Glossary>,
    styles: BTreeMap<Locale, StyleGuide>,
    memories: BTreeMap<Locale, Remembered>,
}

impl Gathered {
    /// What the messages translated into `locale` are given.
    fn of<'g>(&'g self, locale: &Locale, code: Option<&'g dyn Code>) -> Material<'g> {
        Material {
            glossary: self.glossary.as_ref(),
            style: self.styles.get(locale),
            memory: self
                .memories
                .get(locale)
                .map(|remembered| &remembered.memory),
            code,
            screens: None,
        }
    }
}
