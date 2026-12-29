//! What a message is to the three-way merge of `hybrid` truth.
//!
//! In `hybrid` truth both the files and the store are written, and a sync
//! brings them together key by key: a three-way merge of the **base**, what
//! the two last agreed on, with the **file**'s value and the **store**'s.
//! The merge is `lunarlight-merge`'s, for any value by key, with its laws held
//! by its own property tests.
//!
//! What Reef says of a catalog to it:
//!
//! - **A message merges whole**, every variant and its description together,
//!   as a [`Held`]. A plural form is never taken from one side and its
//!   neighbour from the other: the result would be a message nobody wrote.
//! - **Two messages are the same where their fingerprints are**
//!   ([`Held::fingerprint`]): a side that did not change a message holds the
//!   base's fingerprint for it, whatever else differs.
//! - **Where it stands moves with it.** The record of each translation is
//!   merged by the same rules ([`Standing`]), and two records are the same
//!   whenever each was made. A text changed on one side alone and moved on the
//!   other alone is a conflict: whoever moved it did not see the text it would
//!   be a move of.
//! - **A record is never taken away alone**: a side that lost the record of a
//!   message it still has is given it again.
//! - **A move of Reef's own gives way** to any change on the other side: it
//!   says that the source changed, which whoever reads the message next finds
//!   again.
//! - **The base is kept whole**, as a [`Holding`] for each sheet at
//!   [`Kind::Base`](crate::Kind::Base), and not only its fingerprints, so a
//!   conflict shows all three sides ([`Sides`]).
//! - **A conflict goes to the [`Queue`](crate::Queue)** as a
//!   [`Conflict::Message`]: an edit on both sides, an edit on one and a
//!   removal on the other, or the same key added on both with different
//!   messages. Neither side is changed until someone chooses.
//!
//! [`Hybrid`](crate::Hybrid) reads the three, and writes what comes of them.

use std::collections::{BTreeMap, BTreeSet};

use lunarlight_merge::Judge;
use lunarlight_store::{Record, Unfit};
use reef_model::Key;
use reef_workflow::{By, Change, Kept, Sidecar, Standing};
use serde::{Deserialize, Serialize};

use crate::sheet::{self, misread};
use crate::{Conflict, Held, Stored};

/// One of the three sides of a merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// What the files and the store last agreed on.
    Base,
    /// What the catalog's file holds.
    File,
    /// What the store holds.
    Store,
}

/// What each side holds of one key, a message or where it stands: nothing
/// where it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sides<T = Held> {
    /// What the files and the store last agreed on.
    pub base: Option<T>,
    /// What the file holds.
    pub file: Option<T>,
    /// What the store holds.
    pub store: Option<T>,
}

impl<T> Default for Sides<T> {
    /// No side holds anything.
    fn default() -> Self {
        Self {
            base: None,
            file: None,
            store: None,
        }
    }
}

impl<T> Sides<T> {
    /// What `side` holds.
    #[must_use]
    pub const fn get(&self, side: Side) -> Option<&T> {
        match side {
            Side::Base => self.base.as_ref(),
            Side::File => self.file.as_ref(),
            Side::Store => self.store.as_ref(),
        }
    }
}

/// What one side holds of one key: the message, and where it stands.
pub type Unit = (Option<Held>, Option<Standing>);

/// What one side holds of a sheet: its messages, and where each stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holding {
    /// Its messages.
    pub messages: Stored,
    /// Where each stands, where that is recorded. A record of a key without
    /// a message is of nothing, and is not here.
    pub standings: BTreeMap<Key, Standing>,
}

impl Holding {
    /// What a side holds that has `messages`, each standing as `standings`
    /// say.
    #[must_use]
    pub fn new(messages: Stored, mut standings: BTreeMap<Key, Standing>) -> Self {
        standings.retain(|key, _| messages.messages.contains_key(key));
        Self {
            messages,
            standings,
        }
    }

    /// The message `key`, and where it stands.
    #[must_use]
    pub fn of(&self, key: &Key) -> Unit {
        let message = self.messages.messages.get(key).cloned();
        (message, self.standings.get(key).cloned())
    }

    /// Makes `key` the message `held` and its record: neither, for none.
    pub fn set(&mut self, key: &Key, (message, standing): Unit) {
        put(&mut self.messages.messages, key, message);
        put(&mut self.standings, key, standing);
    }

    /// The same without `keys`.
    #[must_use]
    pub fn without(mut self, keys: &BTreeSet<Key>) -> Self {
        for key in keys {
            self.set(key, (None, None));
        }
        self
    }

    /// Where the message `key` stands on this side, whose base is `base`: a
    /// record that is gone while its message is there was lost, and is the
    /// base's.
    fn stands<'h>(&'h self, base: &'h Self, key: &Key) -> Option<&'h Standing> {
        self.messages.messages.get(key)?;
        let kept = self.standings.get(key);
        kept.or_else(|| base.standings.get(key))
    }
}

/// Makes `key` hold `value` in `map`, or nothing.
fn put<T>(map: &mut BTreeMap<Key, T>, key: &Key, value: Option<T>) {
    match value {
        Some(value) => map.insert(key.clone(), value),
        None => map.remove(key),
    };
}

/// Whether two records say the same of a translation, whenever each was made.
#[must_use]
pub fn alike(one: Option<&Standing>, other: Option<&Standing>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => {
            let at = other.at;
            Standing { at, ..one.clone() } == *other
        }
        (one, other) => one.is_none() && other.is_none(),
    }
}

/// The change that has `key` stand as `now` says, from what is `kept`: none
/// where it does.
pub(crate) fn change(key: &Key, kept: &Kept, now: Option<&Standing>) -> Option<Change> {
    let was = kept.of(key);
    (was.len() > 1 || !alike(was.first(), now)).then(|| Change {
        key: key.clone(),
        was: was.to_vec(),
        now: now.cloned(),
    })
}

/// Whether two messages are the same: their fingerprints are.
#[must_use]
pub fn says_the_same(one: Option<&Held>, other: Option<&Held>) -> bool {
    one == other || one.map(Held::fingerprint) == other.map(Held::fingerprint)
}

/// Tells the merge which messages changed.
struct Messages;

impl Judge<Key, Held, Held> for Messages {
    fn changed(&self, _: &Key, base: Option<&Held>, side: Option<&Held>) -> bool {
        !says_the_same(base, side)
    }

    fn same(&self, a: &Held, b: &Held) -> bool {
        says_the_same(Some(a), Some(b))
    }
}

/// Tells the merge which records changed.
struct Standings;

impl Judge<Key, Standing, Standing> for Standings {
    fn changed(&self, _: &Key, base: Option<&Standing>, side: Option<&Standing>) -> bool {
        !alike(base, side)
    }

    fn same(&self, a: &Standing, b: &Standing) -> bool {
        alike(Some(a), Some(b))
    }
}

/// What came of a merge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Merged {
    /// Every key that is settled, as both sides are to hold it. One that is
    /// neither here nor in conflict is to be on neither.
    pub settled: Holding,
    /// Each key only someone can settle, a [`Conflict::Message`] with its
    /// three sides, in order.
    pub conflicts: Vec<Conflict>,
}

/// `file` and `store` merged over `base`, what the two last agreed on.
///
/// Where neither side changed a message, or both came to the same, it is as
/// the file holds it.
#[must_use]
pub fn merge(base: &Holding, file: &Holding, store: &Holding) -> Merged {
    let messages = lunarlight_merge::merge(
        &base.messages.messages,
        &file.messages.messages,
        &store.messages.messages,
        &Messages,
    );
    let mut apart: BTreeSet<Key> = messages.conflicts.into_iter().map(|one| one.key).collect();
    let (mut files, mut stores) = (BTreeMap::new(), BTreeMap::new());
    let keys = file.messages.messages.keys();
    let keys: BTreeSet<&Key> = keys
        .chain(store.messages.messages.keys())
        .chain(base.messages.messages.keys())
        .collect();
    for key in &keys {
        let mut each = Records::of(key, base, file, store);
        each.give_way();
        if each.crossed() {
            apart.insert((*key).clone());
        }
        put(&mut files, key, each.file.stands.cloned());
        put(&mut stores, key, each.store.stands.cloned());
    }
    let standings = lunarlight_merge::merge(&base.standings, &files, &stores, &Standings);
    apart.extend(standings.conflicts.into_iter().map(|one| one.key));
    let conflicts = apart.iter().map(|key| {
        let held = |side: &Holding| side.messages.messages.get(key).cloned();
        let stands = |side: &Holding| side.stands(base, key).cloned();
        Conflict::Message {
            key: key.clone(),
            sides: Sides {
                base: held(base),
                file: held(file),
                store: held(store),
            },
            standings: Box::new(Sides {
                base: stands(base),
                file: stands(file),
                store: stands(store),
            }),
        }
    });
    let conflicts = conflicts.collect();
    let messages = Stored {
        messages: messages.merged,
    };
    Merged {
        settled: Holding::new(messages, standings.merged).without(&apart),
        conflicts,
    }
}

/// What one side says of where a message stands.
#[derive(Clone, Copy)]
struct Says<'h> {
    /// Whether it changed the message.
    wrote: bool,
    /// Where the message stands.
    stands: Option<&'h Standing>,
}

/// Where one message stands on each side.
struct Records<'h> {
    base: Option<&'h Standing>,
    file: Says<'h>,
    store: Says<'h>,
}

impl<'h> Records<'h> {
    fn of(key: &Key, base: &'h Holding, file: &'h Holding, store: &'h Holding) -> Self {
        let before = base.messages.messages.get(key);
        let says = |side: &'h Holding| Says {
            wrote: !says_the_same(before, side.messages.messages.get(key)),
            stands: side.stands(base, key),
        };
        Self {
            base: base.standings.get(key),
            file: says(file),
            store: says(store),
        }
    }

    /// Whether `side` moved the message.
    fn moved(&self, side: Says<'_>) -> bool {
        !alike(self.base, side.stands)
    }

    /// Whether all `side` changed is a move of Reef's own.
    fn is_reefs(&self, side: Says<'_>) -> bool {
        let reef = side.stands.is_some_and(|one| one.by == Some(By::Reef));
        reef && !side.wrote && self.moved(side)
    }

    /// Whether all `side` changed is a move of Reef's own, and `other` was
    /// changed by somebody.
    fn yields(&self, side: Says<'_>, other: Says<'_>) -> bool {
        self.is_reefs(side) && (other.wrote || self.moved(other)) && !self.is_reefs(other)
    }

    /// Takes back a move of Reef's own where the other side changed anything.
    fn give_way(&mut self) {
        if self.yields(self.file, self.store) {
            self.file.stands = self.base;
        } else if self.yields(self.store, self.file) {
            self.store.stands = self.base;
        }
    }

    /// Whether one side alone wrote the message and the other alone moved it.
    fn crossed(&self) -> bool {
        let [file, store] = [self.file, self.store].map(|side| (side.wrote, self.moved(side)));
        matches!((file, store), ((true, false), (false, true)))
            || matches!((file, store), ((false, true), (true, false)))
    }
}

/// A base as JSON: its messages as a sheet's record has them, and the records
/// as the text of a sidecar.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    sheet: sheet::Wire,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    standings: String,
}

/// Kept as JSON, as a sheet and its record are kept beside each other.
impl Record for Holding {
    fn to_bytes(&self) -> Result<Vec<u8>, Unfit> {
        let standings = self.standings.iter();
        let made: Vec<Change> = standings
            .map(|(key, standing)| Change {
                key: key.clone(),
                was: Vec::new(),
                now: Some(standing.clone()),
            })
            .collect();
        let empty = Sidecar::parse("").map_err(Unfit::new)?;
        let wire = Wire {
            sheet: sheet::Wire::of(&self.messages),
            standings: empty.write(&made),
        };
        serde_json::to_vec(&wire).map_err(Unfit::new)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Unfit> {
        let wire: Wire = serde_json::from_slice(bytes).map_err(|error| misread(&error))?;
        let sidecar = Sidecar::parse(&wire.standings)
            .map_err(|_| Unfit::new("a base's record of its states is not one Reef writes"))?;
        let standings = sidecar.kept().standings;
        Ok(Self::new(wire.sheet.read()?, standings))
    }
}
