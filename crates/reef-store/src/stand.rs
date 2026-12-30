//! Where the messages of a file stand, and what the file takes of a merge.

use std::collections::{BTreeMap, BTreeSet};

use lunarlight_clock::Clock;
use reef_config::{Authority, Config};
use reef_formats::Error;
use reef_model::{Catalog, Entry, Fingerprint, Key, State, StateMap};
use reef_workflow::{
    Conflict as Standings, Flow, Found, Kept, Reconcile, Reconciled, Standing, StateTable,
};

use crate::catalogs::{CatalogFile, Wanted};
use crate::merge::{Holding, change, says_the_same};
use crate::{Held, Stored};

/// Where the file's messages stand, and what of it only someone can decide.
pub(crate) type Stands = (BTreeMap<Key, Standing>, BTreeMap<Key, Standings>);

/// Whether `stands` is the record of what `held` says: one there is, and not
/// of another text. A record that keeps no text is taken at its word, as
/// reconciling takes it.
pub(crate) fn is_of(stands: Option<&Standing>, held: &Held) -> bool {
    let said = Fingerprint::of_message(&held.message);
    stands.is_some_and(|stands| stands.text.as_ref().is_none_or(|text| *text == said))
}

/// Whether `entry`, the message of `key`, is still the text that was copied
/// from its source, as what is `kept` says: no translation.
pub(crate) fn is_copied(kept: &Kept, key: &Key, entry: &Entry) -> bool {
    let copy = kept.standings.get(key).filter(|one| one.is_copy());
    let source = copy.and_then(|copy| copy.fingerprint.as_ref());
    source == Some(&Fingerprint::of(entry))
}

/// What tells where the messages of a file stand, and what it takes.
pub(crate) struct Stand<'j, C> {
    pub(crate) config: &'j Config,
    pub(crate) file: &'j CatalogFile<'j>,
    pub(crate) table: Option<&'j StateMap>,
    pub(crate) source: &'j Stored,
    pub(crate) store: Holding,
    pub(crate) clock: &'j C,
}

impl<C: Clock> Stand<'_, C> {
    /// Where each of `entries` stands, by what is `kept` in its sidecar and
    /// the state its file says, held to `[state.authority]` as reconciling
    /// holds it; and each only someone can decide.
    ///
    /// Whether its source changed since is left to whoever reads it next. A
    /// file whose text and state are the store's says what a sync that was
    /// interrupted wrote there, and stands as the store's record says.
    pub(crate) fn stands(&self, entries: &BTreeMap<Key, Entry>, kept: &Kept) -> Stands {
        let mut kept = kept.clone();
        kept.standings
            .retain(|key, one| entries.contains_key(key) && !one.is_copy());
        let sources = entries.keys().filter_map(|key| {
            let known = kept.standings.get(key);
            let source = self.source.messages.get(key).map(Held::fingerprint);
            let source = known.map_or(source, |known| known.fingerprint.clone());
            Some((key.clone(), source?))
        });
        let sheet = &self.file.sheet;
        let catalog = Catalog {
            path: sheet.path.clone(),
            locale: sheet.locale.clone(),
            namespace: None,
            entries: entries.values().cloned().collect(),
        };
        let reconcile = Reconcile {
            flow: Flow::of(self.config, &sheet.locale),
            authority: self.authority(),
            table: self.table.map(|table| table as &dyn StateTable),
        };
        let Reconciled {
            standings: now,
            found,
            conflicts,
            ..
        } = reconcile.run(&catalog, &sources.collect(), &kept, self.clock);
        let mut standings = kept.standings;
        for found in found {
            if let Found::Read { key, .. } | Found::Followed { key, .. } = found {
                let stands = self
                    .stored(entries.get(&key))
                    .or_else(|| now.get(&key).cloned());
                standings.extend(stands.map(|stands| (key, stands)));
            }
        }
        let mut undecided = BTreeMap::new();
        for conflict in conflicts {
            let key = conflict.key().clone();
            let twice = matches!(conflict, Standings::Twice { .. });
            match self.stored(entries.get(&key)).filter(|_| !twice) {
                Some(stands) => {
                    standings.insert(key, stands);
                }
                None => {
                    undecided.insert(key, conflict);
                }
            }
        }
        (standings, undecided)
    }

    fn authority(&self) -> Authority {
        self.config.states.authority(self.file.files.format)
    }

    /// The store's record of a message whose text and state are those of
    /// `entry`.
    fn stored(&self, entry: Option<&Entry>) -> Option<Standing> {
        let entry = entry?;
        let held = self.store.messages.messages.get(&entry.key);
        let stands = self.store.standings.get(&entry.key)?;
        let same = says_the_same(held, Some(&Held::of(entry)));
        (same && self.agrees(&stands.state, entry)).then(|| stands.clone())
    }

    /// Whether the file may say of `entry` what it does of a translation in
    /// `state`.
    fn agrees(&self, state: &State, entry: &Entry) -> bool {
        let says = self.table.zip(entry.state.as_ref());
        says.is_none_or(|(table, says)| table.agrees(state, says))
    }

    /// Where a text of the store stands that its file is to be given, and that
    /// the store has no record of: `untracked`, as nobody is known to have
    /// looked at it. A file that says states would say one of it all the same,
    /// and in most a text with nothing beside it is a finished one.
    ///
    /// Nothing where there is a record of it, where the file holds the text
    /// already and says itself how it stands, and where files say no states and
    /// there is no record at all. A record of another text is of nothing: it is
    /// what an edit left that was stopped before it wrote its own.
    pub(crate) fn unrecorded(
        &self,
        key: &Key,
        settled: &Holding,
        entries: &BTreeMap<Key, Entry>,
    ) -> Option<Standing> {
        let (held, stands) = settled.of(key);
        if self.table.is_none() && stands.is_none() {
            return None;
        }
        let held = held?;
        let there = entries.get(key).map(Held::of);
        if is_of(stands.as_ref(), &held) || says_the_same(there.as_ref(), Some(&held)) {
            return None;
        }
        let flow = Flow::of(self.config, &self.file.sheet.locale);
        Some(Standing {
            state: flow.workflow().untracked.clone(),
            fingerprint: self.source.messages.get(key).map(Held::fingerprint),
            text: Some(Fingerprint::of_message(&held.message)),
            at: Some(self.clock.now()),
            ..Standing::missing()
        })
    }

    /// What the file is to hold of `key`, where that is not what it holds: a
    /// message it has otherwise, or whose state moved from what it says.
    pub(crate) fn wanted(
        &self,
        key: &Key,
        settled: &Holding,
        (entries, kept): (&BTreeMap<Key, Entry>, &Kept),
    ) -> Option<Wanted> {
        let there = entries.get(key);
        let (held, stands) = settled.of(key);
        let same = says_the_same(there.map(Held::of).as_ref(), held.as_ref());
        // A file that is silent on a text is told of a move too.
        let told = |state: &State, there: &Entry| {
            let table = self.table;
            table.is_none_or(|table| table.says(state, there.state.as_ref()))
        };
        let moved = stands.as_ref().is_some_and(|stands| {
            change(key, kept, Some(stands)).is_some()
                && there.is_some_and(|there| !told(&stands.state, there))
        });
        if same && !moved {
            return None;
        }
        let entry = held.map(|held| Entry {
            state: stands
                .map(|stands| stands.state)
                .or_else(|| there?.state.clone()),
            references: there.map_or_else(Vec::new, |there| there.references.clone()),
            ..held.entry(key.clone())
        });
        Some(Wanted {
            key: key.clone(),
            entry,
        })
    }

    /// `text` with what is `wanted` written, and each message the file cannot
    /// take, with why: one its format refuses, or reads back otherwise.
    pub(crate) fn written(&self, text: &str, wanted: &[Wanted]) -> (String, Vec<(Key, String)>) {
        let said = |error: Error| error.to_string();
        let write = |text: &str, wanted: &[Wanted]| {
            let read = |text: &str| self.file.read(text).map_err(said);
            let after = self.file.write(text, wanted, self.source);
            let after = after.map_err(said)?;
            let (before, back) = (read(text)?, read(&after)?);
            let asked: BTreeSet<&Key> = wanted.iter().map(|one| &one.key).collect();
            let rest = |entries: &BTreeMap<Key, Entry>| {
                let rest = entries.iter().filter(|(key, _)| !asked.contains(key));
                rest.map(|(key, entry)| (key.clone(), Held::of(entry)))
                    .collect::<Vec<_>>()
            };
            let holds = wanted.iter().all(|one| self.holds(one, back.get(&one.key)));
            if holds && rest(&back) == rest(&before) {
                Ok(after)
            } else {
                Err("its file would not read back as the store has it".to_owned())
            }
        };
        if let Ok(after) = write(text, wanted) {
            return (after, Vec::new());
        }
        // One at a time, so that one it cannot take holds up no other.
        let (mut after, mut refused) = (text.to_owned(), Vec::new());
        for one in wanted {
            match write(&after, std::slice::from_ref(one)) {
                Ok(next) => after = next,
                Err(why) => refused.push((one.key.clone(), why)),
            }
        }
        (after, refused)
    }

    /// Whether the file, which reads `back`, says what was `wanted`. It may
    /// say more of a message than the store does: what a file tells
    /// translators of a message is its own.
    fn holds(&self, wanted: &Wanted, back: Option<&Entry>) -> bool {
        let (Some(entry), Some(back)) = (&wanted.entry, back) else {
            return wanted.entry.is_some() == back.is_some();
        };
        let text = |entry: &Entry| Fingerprint::of_message(&entry.message);
        let described = entry.description.is_none() || entry.description == back.description;
        let stands = entry.state.as_ref();
        described && text(entry) == text(back) && stands.is_none_or(|one| self.agrees(one, back))
    }
}
