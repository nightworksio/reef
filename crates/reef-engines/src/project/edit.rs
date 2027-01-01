//! What a person does to the messages of a project: a translation written,
//! or moved through its workflow, made into files as a run's translations
//! are.
//!
//! [`edit`] reads the catalogs as [`plan`](super::plan) does, holds each
//! translation a person wrote to the checks a catalog is held to, and moves
//! it as the workflow lets them. What passes is made into files by what
//! [`Plan::finish`](super::Plan::finish) makes them with: each catalog with
//! the translation written in and every other byte as it was, its sidecar
//! with where it now stands, and the memory with what it learned. Nothing is
//! written: [`apply`](super::apply) writes the files, each only where it is
//! still what was read.

use std::fmt;

use lunarlight_clock::{Clock, Timestamp};
use lunarlight_files::Files;
use reef_checks::{Guides, Original, Said};
use reef_config::Config;
use reef_formats::{File, Library, Limit};
use reef_memory::Origin;
use reef_model::{
    Entry, Fingerprint, FormatId, Key, Locale, Message, Role, State, Syntax, Variant,
};
use reef_workflow::{Actor, Change as Moved, Flow, Person, Refusal, Standing};

use super::finish::{Accepted, Files as Made, held, remember};
use super::read::Reader;
use super::walk::{Pair, Read, Stood, walk};
use super::{
    Came, Instead, Pending, Project, Reported, Target, Translated, Unread, Written, same,
    translated, unlisted,
};
use crate::validate::{Problem, Translation};

/// What a person asks of one message of one catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// The language.
    pub locale: Locale,
    /// The catalog file its translation is in, from the project's root.
    pub path: String,
    /// Its key.
    pub key: Key,
    /// What it was when they saw it, as [`version`] writes it: the edit is
    /// refused where it is no longer that. Without one, whatever it is.
    pub seen: Option<String>,
    /// What they ask.
    pub wanted: Wanted,
}

/// What a person asks of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// Its translation written as these texts, each by its condition, in
    /// `to`, as [`Flow::write`] lets its writer: they are its author, and a
    /// move after that needs someone else needs someone other than them.
    /// Without a state, it lands where a new translation of theirs lands
    /// first. Texts that are the ones there already are a move to `to`, and
    /// without one they stay where they stand.
    Text {
        /// The texts.
        texts: Vec<Said>,
        /// Where it moves.
        to: Option<State>,
    },
    /// Its translation, as it is, moved to this state as the workflow lets
    /// them.
    Move(State),
    /// Its translation marked outdated by a reviewer: moved to the
    /// workflow's `source_changed`, as a change of its source moves it.
    Outdated,
}

/// What came of one edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edited {
    /// It is written, standing in this state, with what the checks warned
    /// of.
    Written {
        /// Where it stands now.
        state: State,
        /// What the checks warned of.
        warnings: Vec<Problem>,
        /// Whether anything changed: a save of the text there, where it
        /// stands, changes nothing.
        changed: bool,
        /// Whether its text was written, and not only moved.
        wrote: bool,
    },
    /// It fails the checks, and nothing of it is written: what they found,
    /// warnings included.
    Failed(Vec<Problem>),
    /// It is not written, and why.
    Refused(Refused),
}

/// Why an edit was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The project has no such message in that catalog: what it lacks.
    Unknown(String),
    /// The message changed since it was seen: someone else wrote or moved
    /// it.
    Stale,
    /// Where its translations stand cannot be read, or is in conflict, so
    /// nothing of it is written until that is put right: why.
    Unkept(String),
    /// The workflow does not let them move it there.
    Moved(Refusal),
    /// There is no translation to move: one is written first.
    Untranslated,
    /// Its file cannot take it: why.
    Unwritable(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(what) | Self::Unkept(what) | Self::Unwritable(what) => f.write_str(what),
            Self::Stale => f.write_str(
                "it changed since it was read; read it again, and make the change to what it is \
                 now",
            ),
            Self::Moved(refusal) => refusal.fmt(f),
            Self::Untranslated => {
                f.write_str("it has no translation to move; write one, and move that")
            }
        }
    }
}

/// What edits came to: the files to write, and what came of each edit, in
/// their order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edits {
    /// Each file to write, in the order of their paths: the catalogs, the
    /// sidecars and the memory.
    pub files: Vec<Written>,
    /// What came of each edit.
    pub edits: Vec<Edited>,
}

/// Each of `edits` in the language `reef.toml` names, spelled as it spells
/// it, and refused in a language the project is not translated into; and
/// those languages, each once.
fn languages<'c>(
    config: &'c Config,
    edits: &[Edit],
) -> (Vec<Result<Edit, Edited>>, Vec<&'c Locale>) {
    let mut locales: Vec<&Locale> = Vec::new();
    let mut resolved = Vec::new();
    for edit in edits {
        let locale = resolve(config, edit);
        if let Ok(locale) = locale
            && !locales.contains(&locale)
        {
            locales.push(locale);
        }
        resolved.push(locale.map(|locale| Edit {
            locale: locale.clone(),
            ..edit.clone()
        }));
    }
    (resolved, locales)
}

/// The language `reef.toml` translates into that `edit` names.
fn resolve<'c>(config: &'c Config, edit: &Edit) -> Result<&'c Locale, Edited> {
    let unlisted = || Edited::Refused(Refused::Unknown(unlisted(config, &edit.locale)));
    translated(config, &edit.locale).ok_or_else(unlisted)
}

/// Why an edit names a message `key` that the catalog in the source language
/// at `path` does not have.
#[must_use]
pub fn unknown(path: &str, key: &Key) -> Refused {
    Refused::Unknown(format!(
        "`{path}` has no message `{key}` in the source language; name one it has"
    ))
}

/// What a message is now, for an edit to name as what it saw: the
/// fingerprint of its `source`, that of its translation, `-` where it has
/// none, and its state. A change to any of the three makes what was seen
/// stale.
#[must_use]
pub fn version(source: &Entry, translation: Option<&Entry>, standing: &Standing) -> String {
    let made = translation.map_or_else(
        || "-".to_owned(),
        |entry| Fingerprint::of(entry).to_string(),
    );
    format!("{}:{made}:{}", Fingerprint::of(source), standing.state)
}

/// An edit that passed, before it is made into files.
struct Checked {
    pending: Pending,
    translation: Translation,
    state: State,
    moved: Moved,
    /// Whether the memory learns its text: a move changes none.
    learns: bool,
    /// Whether anything changes.
    changed: bool,
}

/// What `edits`, which `person` asks of `project`, come to at the time
/// `clock` tells: each checked and moved, and the files they make.
///
/// # Errors
///
/// The glossary, a style guide or a memory that cannot be read: a
/// translation would be held to less than the project says, and a memory
/// with a broken line would lose it at the next write.
pub async fn edit<F: Files>(
    project: &Project<'_, F>,
    person: &Person,
    edits: &[Edit],
    clock: &impl Clock,
) -> Result<Edits, Unread> {
    edit_over(project, &Instead::new(), person, edits, clock).await
}

/// What [`edit`] makes of `edits` where each file `instead` names is as that
/// has it.
///
/// # Errors
///
/// As [`edit`] says.
pub async fn edit_over<F: Files>(
    project: &Project<'_, F>,
    instead: &Instead,
    person: &Person,
    edits: &[Edit],
    clock: &impl Clock,
) -> Result<Edits, Unread> {
    let config = project.config;
    let (resolved, locales) = languages(config, edits);
    let mut reader = Reader::over(project.files, instead);
    let mut material = reader.material(config, &locales, true).await?;
    let walked = walk(project, &locales, &mut reader, clock).await;
    let asking = Judging {
        config,
        person,
        at: clock.now(),
    };
    let mut targets: Vec<Target> = Vec::new();
    let mut translated = Translated::default();
    let mut checked: Vec<Result<Checked, Edited>> = Vec::new();
    for (asked, resolved) in edits.iter().zip(resolved) {
        translated.messages.push(Reported {
            path: asked.path.clone(),
            locale: asked.locale.clone(),
            key: asked.key.clone(),
            came: Came::Queued,
            errors: Vec::new(),
        });
        let edit = match resolved {
            Ok(edit) => edit,
            Err(edited) => {
                checked.push(Err(edited));
                continue;
            }
        };
        let edit = &edit;
        let found = walked
            .pairs
            .iter()
            .find(|pair| same(&pair.locale, &edit.locale) && pair.opened.path == edit.path)
            .and_then(|pair| Some((pair, walked.sources.get(pair.source)?)));
        let Some((pair, read)) = found else {
            let what = format!(
                "the project has no catalog `{}` in `{}`; name one that its `[[catalog]]`s place",
                edit.path, edit.locale
            );
            checked.push(Err(Edited::Refused(Refused::Unknown(what))));
            continue;
        };
        let guides = Guides {
            glossary: material.glossary.as_ref(),
            style: material.styles.get(&edit.locale),
        };
        checked.push(asking.check(edit, (pair, read), guides, &mut targets));
    }
    let accepted: Vec<Accepted<'_>> = checked
        .iter()
        .enumerate()
        .filter_map(|(report, checked)| {
            let checked = checked.as_ref().ok()?;
            Some(Accepted {
                pending: &checked.pending,
                target: targets.get(checked.pending.target)?,
                translation: checked.translation.clone(),
                origin: Origin::Human(Some(person.id.clone())),
                state: checked.state.clone(),
                moved: checked.moved.clone(),
                report,
                wrote: checked.learns,
            })
        })
        .collect();
    let made = Made {
        texts: &reader.texts,
        starts: &walked.starts,
    };
    let written = made.catalogs(config, &accepted, &mut translated);
    let accepted: Vec<&Accepted<'_>> = accepted
        .iter()
        .filter(|accepted| written.texts.contains_key(&accepted.report))
        .collect();
    made.sidecars(&accepted, &written, &mut translated);
    let learned: Vec<&Accepted<'_>> = accepted
        .iter()
        .copied()
        .filter(|accepted| {
            checked
                .get(accepted.report)
                .is_some_and(|checked| checked.as_ref().is_ok_and(|checked| checked.learns))
        })
        .collect();
    remember(&mut material.memories, &learned, clock, &mut translated);
    translated
        .files
        .sort_by(|one, other| one.path.cmp(&other.path));
    Ok(Edits {
        edits: outcomes(checked, &translated.messages),
        files: translated.files,
    })
}

/// What came of each of `checked`, which `reported` says of as its files
/// were made: one its file could not take is refused.
fn outcomes(checked: Vec<Result<Checked, Edited>>, reported: &[Reported]) -> Vec<Edited> {
    let each = checked.into_iter().zip(reported);
    each.map(|(checked, reported)| match (checked, &reported.came) {
        (Err(edited), _) => edited,
        (Ok(_), Came::Refused(why)) => Edited::Refused(Refused::Unwritable(why.clone())),
        (Ok(checked), _) => Edited::Written {
            state: checked.state,
            warnings: checked.translation.warnings().to_vec(),
            changed: checked.changed,
            wrote: checked.learns,
        },
    })
    .collect()
}

/// Who asks, by what rules, and when: what judges a person's edit of a
/// message wherever the message is kept, in a catalog file or in a store.
#[derive(Debug, Clone, Copy)]
pub struct Judging<'a> {
    /// The project's configuration: its checks and its workflows.
    pub config: &'a Config,
    /// Who asks.
    pub person: &'a Person,
    /// When.
    pub at: Timestamp,
}

/// A message as an edit of it is judged.
#[derive(Debug, Clone, Copy)]
pub struct Judged<'m> {
    /// Its entry in the source language.
    pub source: &'m Entry,
    /// The format of the catalog it is in.
    pub format: FormatId,
    /// Its translation, where it has one.
    pub existing: Option<&'m Entry>,
    /// Where its translation stands.
    pub standing: &'m Standing,
    /// How long its translation may be, where its place says.
    pub limit: Option<Limit>,
    /// What the library that shows it holds its translation to, where its
    /// format has one.
    pub library: Option<&'m Library>,
    /// What the glossary and the style guide of its language ask.
    pub guides: Guides<'m>,
}

/// What an edit that passed comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The texts to write.
    pub texts: Vec<Said>,
    /// Where the translation then stands.
    pub now: Standing,
    /// What the checks warned of.
    pub warnings: Vec<Problem>,
    /// Whether the memory learns the texts: a move changes none. It is
    /// whether the text was written.
    pub learns: bool,
    /// Whether the record or the text changes: a save of the text there,
    /// where it stands, changes neither.
    pub changed: bool,
}

impl Judging<'_> {
    /// `edit` of `message`: refused where its language is not one the
    /// project is translated into, the message moved since it was seen or
    /// the workflow does not let them, failed where it fails the
    /// checks, and otherwise what to write and where it then stands.
    ///
    /// # Errors
    ///
    /// What comes of an edit that is not written, as [`Edited`] says.
    pub fn judge(&self, edit: &Edit, message: &Judged<'_>) -> Result<Verdict, Edited> {
        let refused = |why: Refused| Edited::Refused(why);
        let locale = resolve(self.config, edit)?;
        if edit.seen.as_ref().is_some_and(|seen| {
            *seen != version(message.source, message.existing, message.standing)
        }) {
            return Err(refused(Refused::Stale));
        }
        let fingerprint = Fingerprint::of(message.source);
        let (texts, now, learns) = self
            .moved(edit, message.existing, message.standing, &fingerprint)
            .map_err(refused)?;
        let problems = if matches!(edit.wanted, Wanted::Outdated) {
            Vec::new()
        } else {
            let source = &message.source.message;
            let original = Original {
                library: message.library.cloned(),
                ..Original::of(source, message.format, locale, message.limit)
            };
            reef_checks::message(&original, &texts, message.guides, self.config)
        };
        if problems.iter().any(Problem::blocks) {
            return Err(Edited::Failed(problems));
        }
        let changed = learns || now != *message.standing;
        Ok(Verdict {
            texts,
            now,
            warnings: problems,
            learns,
            changed,
        })
    }

    /// `edit` of the message of `pair`, which translates `read`, held to the
    /// checks with `guides` and to the workflow, its catalog added to
    /// `targets` where it is not there yet.
    fn check(
        &self,
        edit: &Edit,
        (pair, read): (&Pair, &Read<'_>),
        guides: Guides<'_>,
        targets: &mut Vec<Target>,
    ) -> Result<Checked, Edited> {
        let refused = |why: Refused| Edited::Refused(why);
        let key = &edit.key;
        let entry = read
            .source
            .entries
            .iter()
            .find(|entry| {
                entry.key == *key && entry.message.variants.iter().any(|v| !v.text.is_empty())
            })
            .ok_or_else(|| refused(unknown(&read.place.path, key)))?;
        let Some(stood) = &pair.stood else {
            return Err(refused(Refused::Unkept(format!(
                "where the translations of `{}` stand cannot be read; put its sidecar right first",
                edit.path
            ))));
        };
        if let Some(conflict) = stood
            .reconciled
            .conflicts
            .iter()
            .find(|one| one.key() == key)
        {
            return Err(refused(Refused::Unkept(format!(
                "{conflict}; settle it in the conflict queue first"
            ))));
        }
        let existing = pair
            .opened
            .translated
            .entries
            .iter()
            .find(|has| has.key == *key);
        let standing = stood
            .reconciled
            .standings
            .get(key)
            .cloned()
            .unwrap_or_else(Standing::missing);
        let file = File {
            files: read.files,
            place: &pair.opened.place,
            source: &self.config.project.source,
            text: &pair.opened.text,
        };
        let limit = read.format.limit(&file, key);
        let libraries = read.libraries(&self.config.project.source);
        let message = Judged {
            source: entry,
            format: read.files.format,
            existing,
            standing: &standing,
            limit,
            library: libraries.get(key),
            guides,
        };
        let verdict = self.judge(edit, &message)?;
        let target = target(targets, pair, read, stood);
        let pending = Pending {
            target,
            entry: entry.clone(),
            existing: existing.cloned(),
            from: standing.clone(),
            was: stood.kept.of(key).to_vec(),
            fingerprint: Fingerprint::of(entry),
            limit,
        };
        let by = format!("person:{}", self.person.id);
        let translation = Translation::written(verdict.texts, by, verdict.warnings);
        let placed = targets
            .get(target)
            .ok_or(refused(unknown(&edit.path, key)))?;
        let translation = held(self.config, placed, &pending, translation);
        let translation = translation.map_err(Edited::Failed)?;
        let now = verdict.now;
        Ok(Checked {
            moved: Moved {
                key: key.clone(),
                was: pending.was.clone(),
                now: Some(now.clone()),
            },
            state: now.state,
            pending,
            translation,
            learns: verdict.learns,
            changed: verdict.changed,
        })
    }

    /// The texts `edit` writes, where the message then stands, and whether
    /// the memory learns them. A text that differs from the one there is
    /// written anew, as the workflow lets its writer; one that does not, or
    /// a move, moves the text that is there.
    fn moved(
        &self,
        edit: &Edit,
        existing: Option<&Entry>,
        standing: &Standing,
        fingerprint: &Fingerprint,
    ) -> Result<(Vec<Said>, Standing, bool), Refused> {
        let flow = Flow::of(self.config, &edit.locale);
        let actor = self.person.actor(&edit.locale);
        let kept = || existing.map(reef_checks::said).ok_or(Refused::Untranslated);
        // A text whose writer is not known, where that may be anyone, is
        // the one's who saves it, as it is: so that someone else may take it
        // on.
        let claimed = flow.unattributed(standing);
        let to = match &edit.wanted {
            Wanted::Text { texts, to }
                if claimed || existing.is_none_or(|was| reef_checks::said(was) != *texts) =>
            {
                let text = written(texts);
                let now = flow.write(standing, to.as_ref(), &actor, (fingerprint, &text), self.at);
                return Ok((texts.clone(), now.map_err(Refused::Moved)?, true));
            }
            Wanted::Text { to: None, .. } => return Ok((kept()?, standing.clone(), false)),
            Wanted::Text { to: Some(to), .. } | Wanted::Move(to) => to,
            Wanted::Outdated => {
                let held = self.person.roles.of(&edit.locale);
                return self.outdated(flow, (&actor, &held), standing, kept()?);
            }
        };
        let texts = kept()?;
        if *to == standing.state {
            return Ok((texts, standing.clone(), false));
        }
        let now = flow.advance(standing, to, &actor, fingerprint, self.at);
        Ok((texts, now.map_err(Refused::Moved)?, false))
    }

    /// A translation that stands at `standing`, marked outdated by `actor`,
    /// who holds `held`:
    /// a reviewer's to do, and its source's fingerprint kept as it was, so
    /// that it says what it translated.
    fn outdated(
        &self,
        flow: Flow<'_>,
        (actor, held): (&Actor, &[Role]),
        standing: &Standing,
        texts: Vec<Said>,
    ) -> Result<(Vec<Said>, Standing, bool), Refused> {
        let reviewer = Role::new(Role::REVIEWER);
        let workflow = flow.workflow();
        if !held.iter().any(|role| workflow.holds(role, &reviewer)) {
            return Err(Refused::Moved(Refusal::Role { needed: reviewer }));
        }
        let by = actor.by();
        let now = Standing {
            state: workflow.source_changed.clone(),
            fingerprint: standing.fingerprint.clone(),
            author: standing.kept_author(Some(&by)),
            by: Some(by),
            text: standing.text.clone(),
            at: Some(self.at),
        };
        Ok((texts, now, false))
    }
}

/// The index in `targets` of the catalog of `pair`, added where it is not
/// there yet.
fn target(targets: &mut Vec<Target>, pair: &Pair, read: &Read<'_>, stood: &Stood) -> usize {
    let found = targets.iter().position(|known| {
        known.place.path == pair.opened.path && same(&known.locale, &pair.locale)
    });
    found.unwrap_or_else(|| {
        targets.push(Target::of(read, &pair.locale, &pair.opened, &stood.sidecar));
        targets.len().saturating_sub(1)
    })
}

#[cfg(test)]
mod tests;

/// The fingerprint of the text `texts` say ([`Fingerprint::of_message`]),
/// until its catalog reads it back.
fn written(texts: &[Said]) -> Fingerprint {
    let variants = texts.iter().map(|said| Variant {
        when: reef_checks::conditions(&said.when),
        text: said.text.clone(),
    });
    Fingerprint::of_message(&Message {
        syntax: Syntax::Plain,
        variants: variants.collect(),
    })
}
