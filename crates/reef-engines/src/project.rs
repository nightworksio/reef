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

mod add;
mod answers;
mod apply;
mod edit;
mod files;
mod finish;
mod pictures;
mod pseudo;
mod read;
mod walk;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use lunarlight_clock::Clock;
use lunarlight_files::Files;
use lunarlight_redact::Redactor;
use reef_checks::{Sourceless, Unsourced};
use reef_config::{Config, PerLocale, Proposer};
use reef_context::{Code, Material, Screens, Subject};
use reef_formats::{File, Limit, Place};
use reef_memory::{Glossary, Memory, StyleGuide};
use reef_model::{ContextLevel, Entry, Fingerprint, FormatId, Key, Locale};
use reef_workflow::{Conflict, Standing};

pub use add::{Added, Adding, Like, New, Unadded, add};
pub use answers::{Answers, CACHE};
pub use apply::{Uncommitted, apply, commit};
pub use edit::{
    Edit, Edited, Edits, Judged, Judging, Refused, Verdict, Wanted, edit, edit_over, unknown,
    version,
};
pub use files::{is_walked, read_by};
pub use finish::{Came, Reported, Translated, Written, appended};
pub use pictures::{MARKS, Picture, Pictures, SCREENS, Taken, marks};
pub use pseudo::{Passed, Pseudo, RECORD, Unmade, marked, pseudo, untested};

use crate::chain::{Asks, Job, MEMORY, prepared};
use read::Reader;
use walk::{Noted, Read, Stood, Walk, walk};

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
    /// The only messages asked, by the path of their catalog in the language
    /// and their key: each is translated, again where it is translated
    /// already, as the editor asks for a suggestion or a bulk re-translation.
    /// Without any, every message that wants a translation is.
    pub messages: BTreeSet<(String, Key)>,
    /// The only keys asked, in whichever catalog has them, where they want a
    /// translation: unlike [`messages`](Self::messages), what is translated
    /// already stays as it is. Without any, every key is.
    pub keys: BTreeSet<Key>,
    /// The messages nothing is asked of, whatever else this says, by the path of
    /// their catalog in the language and their key: those that wait for somebody
    /// to choose between the files and the store.
    pub except: BTreeSet<(String, Key)>,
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
                return Err(unlisted(&config, locale));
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

    /// Whether any language it asks for is given the code's usages, by
    /// `config`, so that the code is to be scanned.
    #[must_use]
    pub fn wants_code(&self, config: &Config) -> bool {
        let targets = self.targets(config).into_iter();
        targets
            .map(|locale| config.context.levels.get(locale))
            .any(|level| *level >= ContextLevel::Code)
    }

    /// Whether a run of `config` shows the pictures of the texts, for a
    /// context of level 3.
    fn wants_pictures(&self, config: &Config) -> bool {
        let mut levels = self
            .targets(config)
            .into_iter()
            .map(|locale| config.context.levels.get(locale));
        levels.any(|level| *level >= ContextLevel::Screenshots)
    }

    /// Whether `locale` is one to translate into.
    fn wants(&self, locale: &Locale) -> bool {
        self.locales.is_empty() || self.locales.iter().any(|asked| same(asked, locale))
    }

    /// The languages of `config` to translate into.
    fn targets<'c>(&self, config: &'c Config) -> Vec<&'c Locale> {
        let locales = config.project.locales.iter();
        locales.filter(|locale| self.wants(locale)).collect()
    }
}

/// Whether two tags name the same language.
fn same(one: &Locale, other: &Locale) -> bool {
    one.canonical() == other.canonical()
}

/// That `locale` is not one `config` translates into, the source language and
/// the test language among them, and what to do.
#[must_use]
pub fn unlisted(config: &Config, locale: &Locale) -> String {
    if config.pseudo.is(locale) {
        return format!(
            "`{locale}` is the test language, which `reef pseudo` writes and nobody translates; \
             name one of the languages of `locales` in reef.toml"
        );
    }
    format!(
        "`{locale}` is not a language the project is translated into; \
         add it to `locales` in reef.toml, or name one of them"
    )
}

/// The language `config` translates into that `locale` names, as
/// `reef.toml` spells it, so that every rule of that language is found.
fn translated<'c>(config: &'c Config, locale: &Locale) -> Option<&'c Locale> {
    let locales = config.project.locales.iter();
    locales.into_iter().find(|known| same(known, locale))
}

/// The project a run reads.
#[derive(Clone, Copy)]
pub struct Project<'p, F> {
    /// Its configuration, as [`Asked::narrow`] made it.
    pub config: &'p Config,
    /// Its files, rooted at its root.
    pub files: &'p F,
    /// The path of every file of it, from its root, with `/` between the
    /// parts: where its catalogs are looked for. Those of its test language
    /// are none of them, which [`untested`] takes out.
    pub paths: &'p [String],
    /// Where its code uses each key, for the context of level 2, where the
    /// project was scanned.
    pub code: Option<&'p (dyn Code + Sync)>,
}

/// What some files of a project hold in place of what its files say, by their
/// paths, and nothing for one that is not there: as a branch has them that a
/// run goes on from, or a store that holds the messages in their place.
pub type Instead = BTreeMap<String, Option<Vec<u8>>>;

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
    /// The keys of its source, in the order of that file.
    order: Arc<[Key]>,
}

impl Target {
    /// The catalog of `locale` that `opened` is, beside `read`, whose
    /// translations stand as the sidecar at `sidecar` keeps them.
    fn of(read: &Read<'_>, locale: &Locale, opened: &walk::Opened, sidecar: &str) -> Self {
        Self {
            catalog: read.catalog,
            format: read.files.format,
            place: opened.place.clone(),
            locale: locale.clone(),
            sidecar: sidecar.to_owned(),
            sourced: opened.sourced.clone(),
            order: Arc::clone(&read.order),
        }
    }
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
    plan_over(project, &Instead::new(), asked, redactor, clock).await
}

/// What [`plan`] says of `project` where each file `instead` names is as that
/// has it. The project's paths are the caller's to have as `instead` leaves
/// them.
///
/// # Errors
///
/// As [`plan`] says.
pub async fn plan_over<F: Files>(
    project: &Project<'_, F>,
    instead: &Instead,
    asked: &Asked,
    redactor: &Redactor,
    clock: &impl Clock,
) -> Result<Plan, Unread> {
    let config = project.config;
    let targets = asked.targets(config);
    let mut reader = Reader::over(project.files, instead);
    let material = reader.material(config, &targets, true).await?;
    let pictures = if asked.wants_pictures(config) {
        let read = Pictures::read(project.files, config.screenshots.send).await;
        read.map_err(|what| Unread {
            path: SCREENS.to_owned(),
            what,
        })?
    } else {
        Pictures::default()
    };
    let Walk {
        sources,
        pairs,
        notes,
        starts,
    } = walk(project, &targets, &mut reader, clock).await;
    let unsourced = Unsourced::of(config, project.paths).catalogs.into_iter();
    let unsourced = unsourced.map(|sourceless| sourceless_note(config, &sourceless));
    // A key in conflict is said, translated or not: until someone chooses,
    // nothing of it is written.
    let notes = notes.into_iter().map(|(note, noted)| match noted {
        Noted::Conflict => Note {
            what: format!("{}; it is left as it is until then", note.what),
            ..note
        },
        Noted::Passed | Noted::Unkept => note,
    });
    let mut plan = Plan {
        jobs: Vec::new(),
        pending: Vec::new(),
        targets: Vec::new(),
        texts: BTreeMap::new(),
        starts,
        memories: BTreeMap::new(),
        notes: unsourced.chain(notes).collect(),
    };
    // A catalog whose sidecar cannot be read is not written: where its
    // translations stand would be lost.
    for (read, pair, stood) in pairs.into_iter().filter_map(|pair| {
        let read = sources.get(pair.source)?;
        let stood = pair.stood?;
        Some((read, (pair.locale, pair.opened), stood))
    }) {
        let code = project.code.map(|code| code as &dyn Code);
        let material = material.of(&pair.0, code, &pictures);
        let context = Context {
            project,
            asked,
            asks: Asks::of(&material),
            material,
            redactor,
        };
        plan_into(read, pair, stood, &context, &mut plan);
    }
    plan.texts.extend(reader.texts);
    plan.memories = material.memories;
    Ok(plan)
}

/// What `reef check` holds to the gate in `project`, as `asked` narrows it to
/// its languages: each catalog of the source language and each catalog it is
/// translated into, read as [`plan`] reads them, with the keys whose source
/// changed since, the length each place takes, the glossary and the style
/// guides. A catalog that is not there yet holds nothing, and one whose
/// sidecar cannot be read is gathered without what is outdated in it: a
/// note says why, as one says what was passed over and what is in
/// conflict.
///
/// # Errors
///
/// The glossary or a style guide that cannot be read: the gate would hold
/// the translations to less than the project says.
pub async fn gather<F: Files>(
    project: &Project<'_, F>,
    asked: &Asked,
    clock: &impl Clock,
) -> Result<reef_checks::Project, Unread> {
    Ok(survey(project, asked, clock).await?.project)
}

/// What the editor shows of a project: what [`gather`] reads, and where each
/// translation of each catalog it is translated into stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Survey {
    /// The project, as [`gather`] reads it.
    pub project: reef_checks::Project,
    /// Where each translation stands, by key, for each of the project's
    /// targets in their order: none for a catalog whose sidecar cannot be
    /// read, and nothing of a key in conflict.
    pub standings: Vec<Option<BTreeMap<Key, Standing>>>,
    /// What is in conflict, for each of the project's targets in their
    /// order: nothing for a catalog whose sidecar cannot be read.
    pub conflicts: Vec<Vec<Conflict>>,
}

/// What [`gather`] reads of `project`, as `asked` narrows it to its
/// languages, with where each translation stands, reconciled at the time
/// `clock` tells.
///
/// # Errors
///
/// As [`gather`] says.
pub async fn survey<F: Files>(
    project: &Project<'_, F>,
    asked: &Asked,
    clock: &impl Clock,
) -> Result<Survey, Unread> {
    survey_over(project, &Instead::new(), asked, clock).await
}

/// What [`survey`] reads of `project` where each file `instead` names is as
/// that has it.
///
/// # Errors
///
/// As [`gather`] says.
pub async fn survey_over<F: Files>(
    project: &Project<'_, F>,
    instead: &Instead,
    asked: &Asked,
    clock: &impl Clock,
) -> Result<Survey, Unread> {
    surveyed(project, instead, &asked.targets(project.config), clock).await
}

/// What [`survey_over`] reads of `project` in its source language alone: its
/// catalogs, its glossary, and no translation.
///
/// # Errors
///
/// The glossary that cannot be read.
pub async fn sources<F: Files>(
    project: &Project<'_, F>,
    instead: &Instead,
    clock: &impl Clock,
) -> Result<Survey, Unread> {
    surveyed(project, instead, &[], clock).await
}

async fn surveyed<F: Files>(
    project: &Project<'_, F>,
    instead: &Instead,
    targets: &[&Locale],
    clock: &impl Clock,
) -> Result<Survey, Unread> {
    let config = project.config;
    let mut reader = Reader::over(project.files, instead);
    let material = reader.material(config, targets, false).await?;
    let walk = walk(project, targets, &mut reader, clock).await;
    let source = &config.project.source;
    let mut unsourced = Unsourced::of(config, project.paths);
    let read = |locale: &Locale| targets.iter().any(|target| same(target, locale));
    unsourced.files.retain(|_, locale| read(locale));
    let mut gathered = reef_checks::Project {
        glossary: material.glossary,
        styles: material.styles,
        unsourced,
        ..reef_checks::Project::default()
    };
    let (mut standings, mut conflicts) = (Vec::new(), Vec::new());
    let pairs = walk.pairs.into_iter();
    for (read, pair) in pairs.filter_map(|pair| Some((walk.sources.get(pair.source)?, pair))) {
        let opened = pair.opened;
        let file = File {
            files: read.files,
            place: &opened.place,
            source,
            text: &opened.text,
        };
        let entries = read.source.entries.iter();
        let limits = entries.filter_map(|entry| {
            let limit = read.format.limit(&file, &entry.key)?;
            Some((entry.key.clone(), limit))
        });
        let limits = limits.collect();
        standings.push(
            pair.stood
                .as_ref()
                .map(|stood| stood.reconciled.standings.clone()),
        );
        let stood = pair.stood.as_ref();
        conflicts.push(stood.map_or_else(Vec::new, |stood| stood.reconciled.conflicts.clone()));
        gathered.targets.push(reef_checks::Target {
            source: pair.source,
            path: opened.path,
            catalog: opened.translated,
            outdated: pair.stood.map(|stood| stood.outdated).unwrap_or_default(),
            limits,
        });
    }
    gathered.sources = walk
        .sources
        .into_iter()
        .map(|read| {
            let file = File {
                files: read.files,
                place: &read.place,
                source,
                text: &read.text,
            };
            // The file was read, so it reads.
            let kept = read.format.kept(&file).unwrap_or_default();
            let faults = read.format.faults(&file).unwrap_or_default();
            let libraries = read.libraries(source);
            reef_checks::Source {
                kept: kept.into_iter().filter_map(|kept| kept.key).collect(),
                path: read.place.path,
                format: read.files.format,
                catalog: read.source,
                faults,
                libraries,
            }
        })
        .collect();
    for (note, noted) in walk.notes {
        let said = reef_checks::Note {
            path: note.path,
            what: note.what,
        };
        match noted {
            Noted::Passed => gathered.passed.push(said),
            Noted::Unkept => gathered.unkept.push(said),
            Noted::Conflict => gathered.conflicts.push(said),
        }
    }
    Ok(Survey {
        project: gathered,
        standings,
        conflicts,
    })
}

/// What a run says of a `[[catalog]]` it has nothing to translate from.
fn sourceless_note(config: &Config, sourceless: &Sourceless) -> Note {
    let at = config.catalog_at(sourceless.catalog);
    let line = at.line();
    let line = line.map_or_else(String::new, |line| format!("line {line}: "));
    Note {
        path: at.file().to_owned(),
        what: line + &sourceless.said(config),
    }
}

/// What is said of an `error`, after `what`.
fn saying<E: fmt::Display>(what: &'static str) -> impl FnOnce(E) -> String {
    move |error| format!("{what}: {error}")
}

/// What every message of a plan is prepared with.
struct Context<'c, F> {
    project: &'c Project<'c, F>,
    asked: &'c Asked,
    material: Material<'c>,
    /// What of that every translation is held to.
    asks: Asks,
    redactor: &'c Redactor,
}

/// Plans the translation of `read` into the language of `opened`, its
/// catalog there, whose translations stand as `stood` says.
fn plan_into<F>(
    read: &Read<'_>,
    (locale, opened): (Locale, walk::Opened),
    stood: Stood,
    context: &Context<'_, F>,
    plan: &mut Plan,
) {
    let config = context.project.config;
    let Stood {
        sidecar,
        kept,
        reconciled,
        outdated,
    } = stood;
    let target = plan.targets.len();
    plan.targets
        .push(Target::of(read, &locale, &opened, &sidecar));
    let mut libraries = read.libraries(&config.project.source);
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
        // A key in conflict was noted as the walk found it: until someone
        // chooses, nothing of it is written.
        if reconciled.conflicts.iter().any(|one| one.key() == key) {
            continue;
        }
        let existing = opened.translated.entries.iter().find(|has| has.key == *key);
        let standing = reconciled.standings.get(key);
        let at = (opened.path.clone(), key.clone());
        if context.asked.except.contains(&at) {
            continue;
        }
        let messages = &context.asked.messages;
        let named = messages.contains(&at);
        if !messages.is_empty() && !named {
            continue;
        }
        let keys = &context.asked.keys;
        if !keys.is_empty() && !keys.contains(key) {
            continue;
        }
        if existing.is_some() && !named && !(context.asked.outdated && outdated.contains(key)) {
            continue;
        }
        let file = File {
            files: read.files,
            place: &opened.place,
            source: &config.project.source,
            text: &opened.text,
        };
        let limit = read.format.limit(&file, key);
        let subject = Subject {
            catalog: &read.source,
            format: read.files.format,
            entry,
            target: &locale,
            translations: Some(&opened.translated),
            max_length: limit.map(|limit| u32::try_from(limit.most).unwrap_or(u32::MAX)),
        };
        let job = prepared(
            &subject,
            &context.material,
            &context.asks,
            config,
            context.redactor,
        );
        plan.jobs.push(job.shown_by(libraries.remove(key)));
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
    fn of<'g>(
        &'g self,
        locale: &Locale,
        code: Option<&'g dyn Code>,
        pictures: &'g Pictures,
    ) -> Material<'g> {
        Material {
            glossary: self.glossary.as_ref(),
            style: self.styles.get(locale),
            memory: self
                .memories
                .get(locale)
                .map(|remembered| &remembered.memory),
            code,
            screens: (!pictures.is_empty()).then_some(pictures as &dyn Screens),
        }
    }
}
