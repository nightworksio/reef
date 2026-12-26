//! Where each translation of a catalog stands now: the record, the catalog
//! and its source, put together.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lunarlight_clock::Clock;
use lunarlight_shown::Shown;
use reef_config::Authority;
use reef_model::{Catalog, Entry, Fingerprint, Key, State};

use crate::{By, Change, Flow, Kept, Standing, StateTable};

/// What reconciling one catalog in one locale is held to.
#[derive(Clone, Copy)]
pub struct Reconcile<'a> {
    /// The workflow of the catalog's locale.
    pub flow: Flow<'a>,
    /// Who is believed about a state the catalog's format writes.
    pub authority: Authority,
    /// How the format's states meet the workflow's, for a format that writes
    /// them.
    pub table: Option<&'a dyn StateTable>,
}

/// Where each translation of a catalog stands, and what reconciling found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Where each translation stands, by key. A key in conflict has none
    /// until someone chooses.
    pub standings: BTreeMap<Key, Standing>,
    /// What to make of the record, so that it says so too.
    pub changes: Vec<Change>,
    /// The state to write to the file for each translation whose file says
    /// a state its standing is not written as: Reef moved it, or the record
    /// won. Each goes to the format as its entry's state when the changes
    /// are written, so that the file and the record say the same again. The
    /// file is written first: a record that says more than its file reads as
    /// a move made in the file.
    pub to_file: BTreeMap<Key, State>,
    /// What moved, and why, key by key.
    pub found: Vec<Found>,
    /// What only someone can decide, key by key. Neither side is changed.
    pub conflicts: Vec<Conflict>,
}

/// Something reconciling did to a translation's record, or saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The translation had no record, and is recorded in the state the
    /// workflow gives one: `untracked`.
    Untracked {
        /// Its key.
        key: Key,
        /// That state.
        state: State,
    },
    /// The translation had no record, and is recorded in the state its file
    /// writes.
    Read {
        /// Its key.
        key: Key,
        /// That state.
        state: State,
    },
    /// The source changed since it was translated.
    Outdated {
        /// Its key.
        key: Key,
        /// The state it was in.
        was: State,
        /// The state the workflow moves it to.
        now: State,
    },
    /// The key is no longer in the catalog, and its record goes.
    Pruned {
        /// Its key.
        key: Key,
        /// What was kept for it.
        kept: Vec<Standing>,
    },
    /// The file says a state the record's is not written as, and the record
    /// follows the file, which wins. It translates the source now, unless the
    /// source changed since the record and nobody was told yet: then whoever
    /// moved it may have had the old one in front of them, and
    /// [`Found::Outdated`] comes after.
    Followed {
        /// Its key.
        key: Key,
        /// The state the record had.
        was: State,
        /// The state the file says.
        now: State,
    },
    /// The file says a state the record's is not written as, and the record
    /// wins. The file is put right when the message is next written.
    Behind {
        /// Its key.
        key: Key,
        /// The state the file says.
        file: State,
        /// The state the record holds.
        kept: State,
    },
    /// The text is not the one its record knows: it was changed outside
    /// Reef, and who wrote it is not known.
    Rewritten {
        /// Its key.
        key: Key,
    },
    /// The file says a state the workflow does not have, which is passed
    /// over.
    Foreign {
        /// Its key.
        key: Key,
        /// That state.
        state: State,
    },
}

impl Found {
    /// The key it is about.
    #[must_use]
    pub const fn key(&self) -> &Key {
        match self {
            Self::Untracked { key, .. }
            | Self::Read { key, .. }
            | Self::Outdated { key, .. }
            | Self::Pruned { key, .. }
            | Self::Followed { key, .. }
            | Self::Behind { key, .. }
            | Self::Rewritten { key }
            | Self::Foreign { key, .. } => key,
        }
    }
}

impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key = Shown(self.key().as_str());
        match self {
            Self::Untracked { state, .. } => write!(
                f,
                "`{key}` had no record, and is recorded as `{}`",
                shown(state)
            ),
            Self::Read { state, .. } => write!(
                f,
                "`{key}` had no record, and is recorded as `{}`, as its file says",
                shown(state)
            ),
            Self::Outdated { was, now, .. } => write!(
                f,
                "the source of `{key}` changed, so it moved from `{}` to `{}`",
                shown(was),
                shown(now)
            ),
            Self::Pruned { .. } => write!(
                f,
                "`{key}` is no longer in the catalog, and its record is removed"
            ),
            Self::Followed { was, now, .. } => write!(
                f,
                "the file moved `{key}` from `{}` to `{}`, and the record follows it",
                shown(was),
                shown(now)
            ),
            Self::Behind { file, kept, .. } => write!(
                f,
                "the file says `{key}` is `{}`, but the record holds `{}`, \
                 which is written to the file with the message",
                shown(file),
                shown(kept)
            ),
            Self::Rewritten { .. } => write!(
                f,
                "the text of `{key}` changed outside Reef, so who wrote it is not known"
            ),
            Self::Foreign { state, .. } => write!(
                f,
                "the file says `{key}` is `{}`, which the workflow has no state for, \
                 so it is passed over",
                shown(state)
            ),
        }
    }
}

/// `state` as a terminal may be given it: a record's and a file's are whatever
/// someone wrote there.
fn shown(state: &State) -> Shown<'_> {
    Shown(state.as_str())
}

/// A translation whose standing only someone can decide. Nothing is changed
/// until they do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conflict {
    /// The record holds the key more than once: two branches each moved it,
    /// and git kept both.
    Twice {
        /// Its key.
        key: Key,
        /// Each standing it was given.
        kept: Vec<Standing>,
    },
    /// The file says a state the record's is not written as: someone moved
    /// it in the file, or the record moved without the file.
    Disagree {
        /// Its key.
        key: Key,
        /// What the record holds.
        kept: Standing,
        /// The state the file says.
        file: State,
    },
}

impl Conflict {
    /// The key it is about.
    #[must_use]
    pub const fn key(&self) -> &Key {
        match self {
            Self::Twice { key, .. } | Self::Disagree { key, .. } => key,
        }
    }
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key = Shown(self.key().as_str());
        match self {
            Self::Twice { kept, .. } => {
                let states: Vec<String> = kept
                    .iter()
                    .map(|kept| format!("`{}`", shown(&kept.state)))
                    .collect();
                write!(
                    f,
                    "`{key}` was moved on two branches, to {}; choose where it stands",
                    states.join(" and ")
                )
            }
            Self::Disagree { kept, file, .. } => write!(
                f,
                "the file says `{key}` is `{}`, and the record `{}`; choose where it stands",
                shown(file),
                shown(&kept.state)
            ),
        }
    }
}

/// The fingerprint of every message of the source language's `catalog`, by
/// key.
#[must_use]
pub fn fingerprints(catalog: &Catalog) -> BTreeMap<Key, Fingerprint> {
    let mut fingerprints = BTreeMap::new();
    for entry in &catalog.entries {
        fingerprints
            .entry(entry.key.clone())
            .or_insert_with(|| Fingerprint::of(entry));
    }
    fingerprints
}

impl Reconcile<'_> {
    /// Where each translation of `catalog` stands, from what `kept` records
    /// for it, the states its file writes, and its source's fingerprints,
    /// `sources`, at the time `clock` tells.
    ///
    /// - A translation without a record is recorded as its file says, where
    ///   the file is believed and says, and as the workflow's `untracked`
    ///   otherwise.
    /// - One with a record stands where it says while the file says what
    ///   that state is written as. Where the file says something else, the
    ///   authority settles it ([`Found::Followed`], [`Found::Behind`]) or it is
    ///   a conflict ([`Conflict::Disagree`]).
    /// - One whose source changed since moves to the workflow's
    ///   `source_changed` ([`Flow::refresh`]).
    /// - One recorded without a fingerprint, as its source was not there
    ///   then, takes its source's, so that the next change is seen.
    /// - A record of a key the catalog no longer has goes ([`Found::Pruned`]).
    #[must_use]
    pub fn run(
        &self,
        catalog: &Catalog,
        sources: &BTreeMap<Key, Fingerprint>,
        kept: &Kept,
        clock: &impl Clock,
    ) -> Reconciled {
        let now = clock.now();
        let mut entries: BTreeMap<&Key, &Entry> = BTreeMap::new();
        for entry in &catalog.entries {
            entries.entry(&entry.key).or_insert(entry);
        }
        let keys: BTreeSet<&Key> = entries
            .keys()
            .copied()
            .chain(kept.standings.keys())
            .chain(kept.twice.keys())
            .collect();
        let mut reconciled = Reconciled::default();
        for key in keys {
            let was = kept.standings.get(key);
            let Some(entry) = entries.get(key) else {
                let all = kept.of(key).to_vec();
                reconciled.changes.push(Change {
                    key: key.clone(),
                    was: all.clone(),
                    now: None,
                });
                reconciled.found.push(Found::Pruned {
                    key: key.clone(),
                    kept: all,
                });
                continue;
            };
            if let Some(twice) = kept.twice.get(key) {
                reconciled.conflicts.push(Conflict::Twice {
                    key: key.clone(),
                    kept: twice.clone(),
                });
                continue;
            }
            let source = sources.get(key);
            let Some((mut standing, file)) =
                self.believed(key, entry, was, source, now, &mut reconciled)
            else {
                continue;
            };
            if let Some(source) = source
                && let Some(moved) = self.flow.refresh(&standing, source, now)
            {
                reconciled.found.push(Found::Outdated {
                    key: key.clone(),
                    was: standing.state,
                    now: moved.state.clone(),
                });
                standing = moved;
            }
            if standing.fingerprint.is_none() && self.translates(&standing.state) {
                standing.fingerprint = source.cloned();
            }
            if let Some(file) = file
                && !self.agree(&standing.state, &file)
            {
                reconciled
                    .to_file
                    .insert(key.clone(), standing.state.clone());
            }
            if was != Some(&standing) {
                reconciled.changes.push(Change {
                    key: key.clone(),
                    was: kept.of(key).to_vec(),
                    now: Some(standing.clone()),
                });
            }
            reconciled.standings.insert(key.clone(), standing);
        }
        reconciled
    }

    /// Where the translation `entry` stands by its record `was` and its
    /// file, before its source is looked at, with the state its file says
    /// that the workflow has, or none for a conflict.
    fn believed(
        &self,
        key: &Key,
        entry: &Entry,
        was: Option<&Standing>,
        source: Option<&Fingerprint>,
        now: jiff::Timestamp,
        reconciled: &mut Reconciled,
    ) -> Option<(Standing, Option<State>)> {
        let workflow = self.flow.workflow();
        let mut file = entry.state.clone();
        if let Some(state) = file.take_if(|state| !workflow.states.contains(state)) {
            reconciled.found.push(Found::Foreign {
                key: key.clone(),
                state,
            });
        }
        let believed = self.authority != Authority::Sidecar;
        let text = kept_text(entry);
        let fresh = |state: &State| Standing {
            state: state.clone(),
            fingerprint: source.cloned(),
            by: None,
            author: None,
            text: text.clone(),
            at: Some(now),
        };
        // A text that is not the one its record knows was changed outside
        // Reef: who wrote it is not known.
        let rewritten = was.is_some_and(|record| {
            record
                .text
                .as_ref()
                .is_some_and(|known| Some(known) != text.as_ref())
        });
        if rewritten {
            reconciled.found.push(Found::Rewritten { key: key.clone() });
        }
        let standing = match (was, &file) {
            (None, Some(file)) if believed => {
                reconciled.found.push(Found::Read {
                    key: key.clone(),
                    state: file.clone(),
                });
                fresh(file)
            }
            (None, _) => {
                reconciled.found.push(Found::Untracked {
                    key: key.clone(),
                    state: workflow.untracked.clone(),
                });
                fresh(&workflow.untracked)
            }
            (Some(record), Some(file)) if believed && !self.agree(&record.state, file) => {
                if self.authority == Authority::Both {
                    reconciled.conflicts.push(Conflict::Disagree {
                        key: key.clone(),
                        kept: record.clone(),
                        file: file.clone(),
                    });
                    return None;
                }
                reconciled.found.push(Found::Followed {
                    key: key.clone(),
                    was: record.state.clone(),
                    now: file.clone(),
                });
                // Whoever moved on one that was said to be outdated had its
                // new source in front of them. Where nobody was told yet, the
                // move may be older than the new source, so the record keeps
                // the one it translates, and that outdates it.
                let untold = self.translates(&record.state)
                    && source.is_some_and(|source| record.is_behind(source));
                let mut followed = fresh(file);
                if untold {
                    followed.fingerprint.clone_from(&record.fingerprint);
                }
                // Who moved it in the file is not known, and who wrote its
                // text is as it was: a move in a file keeps the text, as one
                // in Reef does, unless the text changed too, or the record
                // keeps no text to tell.
                followed.author = match record.writer() {
                    Some(writer) if !rewritten && record.text.is_some() => Some(writer.clone()),
                    _ => followed.translated().then_some(By::Unknown),
                };
                followed
            }
            (Some(record), _) if rewritten => Standing {
                by: None,
                author: Some(By::Unknown),
                text,
                at: Some(now),
                ..record.clone()
            },
            (Some(record), _) => record.clone(),
        };
        if !believed
            && let Some(file) = &file
            && !self.agree(&standing.state, file)
        {
            reconciled.found.push(Found::Behind {
                key: key.clone(),
                file: file.clone(),
                kept: standing.state.clone(),
            });
        }
        Some((standing, file))
    }

    /// Whether a translation in `state` is one of the source its record
    /// names: it is there, and not known to be behind.
    fn translates(&self, state: &State) -> bool {
        state.as_str() != State::MISSING && *state != self.flow.workflow().source_changed
    }

    /// Whether a file that says `file` may hold a translation in `kept`.
    fn agree(&self, kept: &State, file: &State) -> bool {
        self.table
            .map_or(kept == file, |table| table.agrees(kept, file))
    }
}

/// What a record keeps of the text of `entry`
/// ([`Fingerprint::of_message`]): nothing where it is empty, as no text is a
/// translation, whatever state its format says it is in.
#[must_use]
pub fn kept_text(entry: &Entry) -> Option<Fingerprint> {
    let said = entry
        .message
        .variants
        .iter()
        .any(|variant| !variant.text.is_empty());
    said.then(|| Fingerprint::of_message(&entry.message))
}
