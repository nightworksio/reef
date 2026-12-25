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
use reef_formats::{File, Limit};
use reef_memory::Origin;
use reef_model::{Entry, Fingerprint, FormatId, Key, Locale, Role, State};
use reef_workflow::{Actor, Change as Moved, Flow, Person, Refusal, Standing};

use super::finish::{Accepted, Files as Made, held, remember};
use super::read::Reader;
use super::walk::{Pair, Read, Stood, walk};
use super::{Came, Pending, Project, Reported, Target, Translated, Unread, Written, same};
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
    /// Its translation written as these texts, each by its condition, and
    /// moved to `to`. Without a state, one that is missing or outdated moves
    /// to the first state the workflow lets them move it to other than where
    /// an engine's translation lands, and any other stays where it is.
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

/// Why an edit names a message `key` that the catalog in the source language
/// at `path` does not have.
#[must_use]
pub fn unknown(path: &str, key: &Key) -> Refused {
    Refused::Unknown(format!(
        "`{path}` has no message `{key}` in the source language; name one it has"
    ))
}

/// What a message is now, for an edit to name as what it saw: the
/// fingerprint of its translation, `-` where it has none, and its state.
#[must_use]
pub fn version(translation: Option<&Entry>, standing: &Standing) -> String {
    let made = translation.map_or_else(
        || "-".to_owned(),
        |entry| Fingerprint::of(entry).to_string(),
    );
    format!("{made}:{}", standing.state)
}

/// An edit that passed, before it is made into files.
struct Checked {
    pending: Pending,
    translation: Translation,
    state: State,
    moved: Moved,
    /// Whether the memory learns its text: a move changes none.
    learns: bool,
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
    let config = project.config;
    let mut locales: Vec<&Locale> = Vec::new();
    for edit in edits {
        if !locales.iter().any(|known| same(known, &edit.locale)) {
            locales.push(&edit.locale);
        }
    }
    let mut reader = Reader::new(project.files);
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
    for edit in edits {
        translated.messages.push(Reported {
            path: edit.path.clone(),
            locale: edit.locale.clone(),
            key: edit.key.clone(),
            came: Came::Queued,
            errors: Vec::new(),
        });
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
        .filter(|accepted| written.contains(&accepted.report))
        .collect();
    made.sidecars(&accepted, &mut translated);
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
    /// Whether the memory learns the texts: a move changes none.
    pub learns: bool,
}

impl Judging<'_> {
    /// `edit` of `message`: refused where the message moved since it was
    /// seen or the workflow does not let them, failed where it fails the
    /// checks, and otherwise what to write and where it then stands.
    ///
    /// # Errors
    ///
    /// What comes of an edit that is not written, as [`Edited`] says.
    pub fn judge(&self, edit: &Edit, message: &Judged<'_>) -> Result<Verdict, Edited> {
        let refused = |why: Refused| Edited::Refused(why);
        if edit
            .seen
            .as_ref()
            .is_some_and(|seen| *seen != version(message.existing, message.standing))
        {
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
            let original = Original::of(source, message.format, &edit.locale, message.limit);
            reef_checks::message(&original, &texts, message.guides, self.config)
        };
        if problems.iter().any(Problem::blocks) {
            return Err(Edited::Failed(problems));
        }
        Ok(Verdict {
            texts,
            now,
            warnings: problems,
            learns,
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
        let message = Judged {
            source: entry,
            format: read.files.format,
            existing,
            standing: &standing,
            limit,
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
        let translation = match targets.get(target) {
            Some(target) => held(self.config, target, &pending, translation),
            None => Ok(translation),
        };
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
        })
    }

    /// The texts `edit` writes, where the message then stands, and whether
    /// the memory learns them.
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
        match &edit.wanted {
            Wanted::Text { texts, to } => {
                let to = match to {
                    Some(to) => to.clone(),
                    None => first(flow, standing, &actor),
                };
                let now = self.lands(flow, standing, &to, &actor, fingerprint)?;
                Ok((texts.clone(), now, true))
            }
            Wanted::Move(to) => {
                let texts = kept()?;
                let now = flow
                    .advance(standing, to, &actor, fingerprint, self.at)
                    .map_err(Refused::Moved)?;
                Ok((texts, now, false))
            }
            Wanted::Outdated => {
                let texts = kept()?;
                let reviewer = Role::new(Role::REVIEWER);
                let held = match &actor {
                    Actor::Person { roles, .. } => roles.as_slice(),
                    Actor::Engine(_) => &[],
                };
                let workflow = flow.workflow();
                if !held.iter().any(|role| workflow.holds(role, &reviewer)) {
                    return Err(Refused::Moved(Refusal::Role { needed: reviewer }));
                }
                let now = Standing {
                    state: workflow.source_changed.clone(),
                    fingerprint: standing.fingerprint.clone(),
                    by: Some(actor.by()),
                    at: Some(self.at),
                };
                Ok((texts, now, false))
            }
        }
    }

    /// Where a translation that stands at `standing` stands once `actor`
    /// wrote it anew in `to`: a move there, as the workflow lets them, or,
    /// where it is in `to` already, the same state, where some transition
    /// into it is theirs to make.
    fn lands(
        &self,
        flow: Flow<'_>,
        standing: &Standing,
        to: &State,
        actor: &Actor,
        fingerprint: &Fingerprint,
    ) -> Result<Standing, Refused> {
        if *to != standing.state {
            return flow
                .advance(standing, to, actor, fingerprint, self.at)
                .map_err(Refused::Moved);
        }
        let workflow = flow.workflow();
        let changed = &workflow.source_changed;
        if standing.is_behind(fingerprint) && standing.state != *changed {
            return Err(Refused::Moved(Refusal::Behind {
                changed: changed.clone(),
            }));
        }
        let mut refusal = Refusal::NoWay {
            from: standing.state.clone(),
            to: to.clone(),
        };
        for way in workflow.transitions.iter().filter(|way| way.to == *to) {
            let before = Standing {
                state: way.from.clone(),
                ..standing.clone()
            };
            match flow.may(&before, to, actor) {
                Ok(_) => {
                    return Ok(Standing {
                        state: to.clone(),
                        fingerprint: Some(fingerprint.clone()),
                        by: Some(actor.by()),
                        at: Some(self.at),
                    });
                }
                Err(why) => refusal = why,
            }
        }
        Err(Refused::Moved(refusal))
    }
}

/// The state a translation written anew moves to where the edit names none:
/// for a missing or outdated one, the first the workflow lets `actor` move
/// it to that is not where an engine's lands, as a person's translation is
/// not a machine's, or that one where it is the only way; and the one it
/// stands in otherwise, where it then stays, if they may put it there.
fn first(flow: Flow<'_>, standing: &Standing, actor: &Actor) -> State {
    let workflow = flow.workflow();
    if standing.state.as_str() != State::MISSING && standing.state != workflow.source_changed {
        return standing.state.clone();
    }
    let moves = flow.moves(standing, actor);
    let machine = workflow.machine.as_ref();
    let found = moves.iter().find(|state| Some(**state) != machine);
    found
        .or_else(|| moves.first())
        .map_or_else(|| standing.state.clone(), |state| (*state).clone())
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
