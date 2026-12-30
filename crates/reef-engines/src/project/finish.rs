//! What came of a run, made into files.

use std::collections::BTreeMap;

use lunarlight_clock::Clock;
use reef_config::{Check, Config};
use reef_formats::{Change, Counted, File, Order};
use reef_memory::{Origin, Provenance};
use reef_model::{Entry, Fingerprint, Key, Locale, Message, State};
use reef_workflow::{Change as Moved, Flow, Sidecar, Standing};

use super::{Pending, Plan, Remembered, Target};
use crate::chain::{Done, MEMORY, Outcome};
use crate::error::EngineError;
use crate::validate::{Problem, Translation};

/// Why a target cannot be written where its catalog or format is not one
/// Reef knows, which a plan never makes.
const UNKNOWN: &str = "its `[[catalog]]` is not known";

/// What a run came to: the files to write, and what came of each message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translated {
    /// Each file to write, in the order of their paths: the catalogs, the
    /// sidecars and the memory.
    pub files: Vec<Written>,
    /// What came of each message, in the order of the plan.
    pub messages: Vec<Reported>,
}

/// A file as it was read, and as it is to be written.
#[derive(Clone, PartialEq, Eq)]
pub struct Written {
    /// Its path, from the project's root.
    pub path: String,
    /// What it held when it was read: nothing where it was not there.
    pub before: Option<Vec<u8>>,
    /// What it is to hold.
    pub after: Vec<u8>,
}

/// A file holds the project's texts, which may hold anything: its `Debug`
/// shows their lengths alone.
impl std::fmt::Debug for Written {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Written")
            .field("path", &self.path)
            .field("before", &self.before.as_ref().map(Vec::len))
            .field("after", &self.after.len())
            .finish()
    }
}

/// What came of one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reported {
    /// The catalog file its translation goes in.
    pub path: String,
    /// The language.
    pub locale: Locale,
    /// Its key.
    pub key: Key,
    /// What came of it.
    pub came: Came,
    /// What each engine that had no proposal said, by its id, in order.
    pub errors: Vec<(String, EngineError)>,
}

/// What came of one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Came {
    /// Its translation passed the checks and is written, in this state.
    Written {
        /// Who proposed it: an engine's id, or `tm-exact`.
        engine: String,
        /// The state it is recorded in.
        state: State,
        /// What the checks warned of.
        warnings: Vec<Problem>,
    },
    /// No proposal passed the checks, or no engine proposed one. Nothing is
    /// written: these are its check results.
    Failed(Vec<Problem>),
    /// A person was asked for it.
    Queued,
    /// The run's budget was spent before it was asked for.
    Stopped,
    /// Its translation passed the checks, and could not be written: the
    /// workflow does not let an engine's translation land where it stands,
    /// or its file cannot hold it.
    Refused(String),
}

/// A translation to write, and where it then stands.
pub(super) struct Accepted<'p> {
    pub(super) pending: &'p Pending,
    pub(super) target: &'p Target,
    pub(super) translation: Translation,
    /// Who the memory learns it from.
    pub(super) origin: Origin,
    pub(super) state: State,
    pub(super) moved: Moved,
    pub(super) report: usize,
    /// Whether it writes its text, and not only moves it: then the record
    /// keeps that text, as its catalog reads it back.
    pub(super) wrote: bool,
}

impl Plan {
    /// What `done`, which [`Run::translate`](crate::Run::translate)
    /// answered for [`Plan::jobs`], comes to, by the `config` the plan was
    /// made with, at the time `clock` tells.
    #[must_use]
    pub fn finish(self, config: &Config, done: Vec<Done>, clock: &impl Clock) -> Translated {
        let Self {
            pending,
            targets,
            texts,
            mut memories,
            starts,
            ..
        } = self;
        let now = clock.now();
        let mut translated = Translated::default();
        let mut accepted: Vec<Accepted<'_>> = Vec::new();
        let each = pending.iter().zip(done);
        let each = each.filter_map(|(pending, done)| {
            targets
                .get(pending.target)
                .map(|target| (pending, target, done))
        });
        for (pending, target, done) in each {
            let report = translated.messages.len();
            let mut reported = Reported {
                path: target.place.path.clone(),
                locale: target.locale.clone(),
                key: pending.entry.key.clone(),
                came: Came::Queued,
                errors: done.errors,
            };
            reported.came = match done.outcome {
                Outcome::Translated(translation) => {
                    match held(config, target, pending, translation) {
                        Ok(translation) => {
                            let flow = Flow::of(config, &target.locale);
                            let engine = translation.engine();
                            let message = Message {
                                syntax: pending.entry.message.syntax,
                                variants: translation.variants(),
                            };
                            let text = Fingerprint::of_message(&message);
                            let source = (&pending.fingerprint, &text);
                            match flow.propose(&pending.from, engine, source, now) {
                                Ok(standing) => {
                                    let state = standing.state.clone();
                                    let came = Came::Written {
                                        engine: engine.to_owned(),
                                        state: state.clone(),
                                        warnings: translation.warnings().to_vec(),
                                    };
                                    accepted.push(Accepted {
                                        pending,
                                        target,
                                        origin: Origin::Engine(engine.to_owned()),
                                        moved: Moved {
                                            key: pending.entry.key.clone(),
                                            was: pending.was.clone(),
                                            now: Some(standing),
                                        },
                                        state,
                                        report,
                                        translation,
                                        wrote: true,
                                    });
                                    came
                                }
                                Err(refusal) => Came::Refused(refusal.to_string()),
                            }
                        }
                        Err(problems) => Came::Failed(problems),
                    }
                }
                Outcome::Failed { problems, .. } => Came::Failed(problems),
                Outcome::Queued(_) => Came::Queued,
                Outcome::Stopped => Came::Stopped,
            };
            translated.messages.push(reported);
        }
        let files = Files {
            texts: &texts,
            starts: &starts,
        };
        let written = files.catalogs(config, &accepted, &mut translated);
        let accepted: Vec<&Accepted<'_>> = accepted
            .iter()
            .filter(|accepted| written.texts.contains_key(&accepted.report))
            .collect();
        files.sidecars(&accepted, &written, &mut translated);
        remember(&mut memories, &accepted, clock, &mut translated);
        translated
            .files
            .sort_by(|one, other| one.path.cmp(&other.path));
        translated
    }
}

/// What was written into catalogs.
#[derive(Default)]
pub(super) struct Wrote {
    /// The fingerprint of each translation written, as its catalog reads it
    /// back, by its report.
    pub(super) texts: BTreeMap<usize, Option<Fingerprint>>,
    /// The texts of the source that stand in new catalogs, as their places are
    /// not translated yet, by the path of the catalog's sidecar.
    copies: BTreeMap<String, Vec<(Key, Fingerprint)>>,
}

/// The files a plan read, and the text each catalog that is not there yet
/// starts from.
pub(super) struct Files<'p> {
    pub(super) texts: &'p BTreeMap<String, Option<String>>,
    pub(super) starts: &'p BTreeMap<String, String>,
}

impl Files<'_> {
    /// Writes each translation of `accepted` into its catalog, and answers
    /// what was written. Those whose file cannot take them are refused, every
    /// one of that file.
    pub(super) fn catalogs(
        &self,
        config: &Config,
        accepted: &[Accepted<'_>],
        translated: &mut Translated,
    ) -> Wrote {
        let mut by_file: BTreeMap<&str, (&Target, Vec<&Accepted<'_>>)> = BTreeMap::new();
        for accepted in accepted {
            let path = accepted.target.place.path.as_str();
            let (_, members) = by_file
                .entry(path)
                .or_insert_with(|| (accepted.target, Vec::new()));
            members.push(accepted);
        }
        let mut written = Wrote::default();
        for (path, (target, members)) in by_file {
            match self.write(config, path, target, &members) {
                Ok((file, mut texts)) => {
                    let new = file.as_ref().is_some_and(|file| file.before.is_none());
                    translated.files.extend(file);
                    for accepted in members {
                        let text = texts.remove(&accepted.pending.entry.key);
                        written.texts.insert(accepted.report, text);
                    }
                    // What else a new file holds is what it started from.
                    if new && !texts.is_empty() {
                        let copies = texts.into_iter().collect();
                        written.copies.insert(target.sidecar.clone(), copies);
                    }
                }
                Err(why) => {
                    for accepted in members {
                        if let Some(reported) = translated.messages.get_mut(accepted.report) {
                            reported.came = Came::Refused(why.clone());
                        }
                    }
                }
            }
        }
        written
    }

    /// The catalog at `path`, of `target`, with the translations of
    /// `members` written in: nothing where that changes no byte; and the
    /// fingerprint of each text in it, as it reads back.
    ///
    /// # Errors
    ///
    /// Why the file cannot take them.
    fn write(
        &self,
        config: &Config,
        path: &str,
        target: &Target,
        members: &[&Accepted<'_>],
    ) -> Result<(Option<Written>, BTreeMap<Key, Fingerprint>), String> {
        let source = &config.project.source;
        let files = config.project.catalogs.get(target.catalog).ok_or(UNKNOWN)?;
        let format = reef_formats::format(target.format).ok_or(UNKNOWN)?;
        let before = self.texts.get(path).cloned().flatten();
        let changes: Vec<Change> = members
            .iter()
            .flat_map(|accepted| changes(accepted, source))
            .collect();
        let text = before
            .clone()
            .or_else(|| self.starts.get(path).cloned())
            .unwrap_or_default();
        let file = File {
            files,
            place: &target.place,
            source,
            text: &text,
        };
        let after = format
            .write_in(&file, &changes, Order::of(&target.order))
            .map_err(|error| format!("its file cannot take it: {error}"))?;
        // What a record keeps of a text is what its catalog reads back, so
        // that a format that writes a message otherwise than it was given
        // tells no change.
        let back = File {
            text: &after,
            ..file
        };
        let read = format.read(&back).unwrap_or_default();
        let catalog = read
            .iter()
            .find(|catalog| super::same(&catalog.locale, &target.locale));
        let texts = catalog.map_or_else(BTreeMap::new, |catalog| {
            let each = catalog.entries.iter();
            each.map(|entry| (entry.key.clone(), Fingerprint::of_message(&entry.message)))
                .collect()
        });
        let written = (before.as_deref() != Some(after.as_str())).then(|| Written {
            path: path.to_owned(),
            before: before.map(String::into_bytes),
            after: after.into_bytes(),
        });
        Ok((written, texts))
    }

    /// Records where each translation of `accepted` stands, in the sidecar of
    /// its catalog, with its text as `written` read it back where it wrote
    /// one: a move keeps what its record knew, and nothing where that was
    /// nothing, as Reef does not know who wrote a text nobody saved in it.
    /// Each text a new catalog copied from its source is recorded as that, so
    /// that nobody takes it for a translation.
    pub(super) fn sidecars(
        &self,
        accepted: &[&Accepted<'_>],
        written: &Wrote,
        translated: &mut Translated,
    ) {
        let mut by_sidecar: BTreeMap<&str, Vec<Moved>> = BTreeMap::new();
        for accepted in accepted {
            let moves = by_sidecar.entry(&accepted.target.sidecar).or_default();
            let mut record = accepted.moved.clone();
            let text = written.texts.get(&accepted.report).cloned().flatten();
            if let Some(now) = record.now.as_mut().filter(|_| accepted.wrote) {
                now.text = text;
            }
            moves.push(record);
        }
        for (path, mut moves) in by_sidecar {
            let before = self.texts.get(path).cloned().flatten();
            let text = before.clone().unwrap_or_default();
            // Every sidecar of a plan was read when it was made, and read.
            let sidecar = Sidecar::parse(&text).ok();
            translated.files.extend(sidecar.map(|sidecar| {
                let kept = sidecar.kept();
                let copies = written.copies.get(path).into_iter().flatten();
                moves.extend(copies.map(|(key, source)| Moved {
                    key: key.clone(),
                    was: kept.of(key).to_vec(),
                    now: Some(Standing::copied(source.clone())),
                }));
                Written {
                    path: path.to_owned(),
                    after: sidecar.write(&moves).into_bytes(),
                    before: before.map(String::into_bytes),
                }
            }));
        }
    }
}

/// Adds what each memory of `memories` learned from `accepted` to its file.
/// What a memory answered itself it knows already.
pub(super) fn remember(
    memories: &mut BTreeMap<Locale, Remembered>,
    accepted: &[&Accepted<'_>],
    clock: &impl Clock,
    translated: &mut Translated,
) {
    let mut learned: BTreeMap<Locale, String> = BTreeMap::new();
    for accepted in accepted {
        let engine = accepted.translation.engine();
        let locale = &accepted.target.locale;
        let Some(remembered) = memories.get_mut(locale).filter(|_| engine != MEMORY) else {
            continue;
        };
        let entry = &accepted.pending.entry;
        let target = Message {
            syntax: entry.message.syntax,
            variants: accepted.translation.variants(),
        };
        let provenance = Provenance {
            origin: accepted.origin.clone(),
            key: Some(entry.key.clone()),
            note: entry.description.clone(),
            state: Some(accepted.state.clone()),
        };
        let line = remembered
            .memory
            .learn(entry.message.clone(), target, provenance, clock);
        if let Some(line) = line {
            let lines = learned.entry(locale.clone()).or_default();
            lines.push_str(&line);
            lines.push('\n');
        }
    }
    for (locale, lines) in learned {
        if let Some(remembered) = memories.get(&locale) {
            translated.files.push(appended(
                &remembered.path,
                remembered.before.clone(),
                &lines,
            ));
        }
    }
}

/// The file at `path`, which held `before`, with `lines` added at its end,
/// on a line of their own.
#[must_use]
pub fn appended(path: &str, before: Option<Vec<u8>>, lines: &str) -> Written {
    let mut after = before.clone().unwrap_or_default();
    if after.last().is_some_and(|last| *last != b'\n') {
        after.push(b'\n');
    }
    after.extend_from_slice(lines.as_bytes());
    Written {
        path: path.to_owned(),
        before,
        after,
    }
}

/// `translation` of `pending`, held to the length its place takes where it
/// counts bytes, which the checks count as characters.
///
/// # Errors
///
/// Every problem found, the warnings among them, where one fails the gate.
pub(super) fn held(
    config: &Config,
    target: &Target,
    pending: &Pending,
    translation: Translation,
) -> Result<Translation, Vec<Problem>> {
    let Some(limit) = pending
        .limit
        .filter(|limit| limit.counted == Counted::Bytes)
    else {
        return Ok(translation);
    };
    let severity = config.checks.severity(Check::Length, &target.locale);
    let problems: Vec<Problem> = translation
        .texts()
        .iter()
        .filter_map(|said| {
            Some(Problem {
                check: Check::Length,
                severity,
                when: said.when.clone(),
                what: reef_checks::too_long(&said.text, limit)?,
            })
        })
        .collect();
    if problems.iter().any(Problem::blocks) {
        let mut all = translation.warnings().to_vec();
        all.extend(problems);
        return Err(all);
    }
    Ok(translation.warned(problems))
}

/// What is written for `accepted`: its source first where its file keeps
/// one beside each translation and has none for it yet, then the
/// translation, in the state it now stands in.
fn changes(accepted: &Accepted<'_>, source: &Locale) -> Vec<Change> {
    let pending = accepted.pending;
    let key = &pending.entry.key;
    let mut changes = Vec::new();
    if accepted
        .target
        .sourced
        .as_ref()
        .is_some_and(|sourced| !sourced.contains(key))
    {
        changes.push(Change::Put {
            locale: source.clone(),
            entry: pending.entry.clone(),
        });
    }
    let message = Message {
        syntax: pending.entry.message.syntax,
        variants: accepted.translation.variants(),
    };
    let entry = match &pending.existing {
        Some(existing) => Entry {
            message,
            state: Some(accepted.state.clone()),
            ..existing.clone()
        },
        None => Entry {
            key: key.clone(),
            message,
            description: None,
            state: Some(accepted.state.clone()),
            references: Vec::new(),
        },
    };
    changes.push(Change::Put {
        locale: accepted.target.locale.clone(),
        entry,
    });
    changes
}
