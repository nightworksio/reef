//! The conflict queue: what only someone can decide, kept until they do.

use std::fmt;

use lunarlight_shown::Shown;
use lunarlight_store::{Change as Made, Kv, Record, RecordError, Records, Unfit};
use reef_model::{Key, Locale, State};
use reef_workflow::sidecar::encode;
use reef_workflow::{Change, Conflict as Standings, Sheet, Sidecar, Standing};
use serde::{Deserialize, Serialize};

use crate::Held;
use crate::merge::{Side, Sides, Unit, alike, says_the_same};
use crate::sheet::WireMessage;
use crate::space::{Kind, Space};

/// What is in conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conflict {
    /// Where a translation stands: two branches each moved it, or its file
    /// and its record say different states, as reconciling finds.
    State(Standings),
    /// A message the files and the store each changed their own way, as the
    /// three-way merge finds: what each side holds.
    Message {
        /// Its key.
        key: Key,
        /// What each side holds.
        sides: Sides,
        /// Where it stands on each side.
        standings: Box<Sides<Standing>>,
    },
}

impl Conflict {
    /// The key it is about.
    #[must_use]
    pub const fn key(&self) -> &Key {
        match self {
            Self::State(standings) => standings.key(),
            Self::Message { key, .. } => key,
        }
    }
}

/// In one line, whatever its key holds.
impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (key, sides, standings) = match self {
            Self::State(standings) => return standings.fmt(f),
            Self::Message {
                key,
                sides,
                standings,
            } => (Shown(key.as_str()), sides, standings),
        };
        let state = |side| {
            let stands: Option<&Standing> = standings.get(side);
            stands.map_or("untracked", |stands| stands.state.as_str())
        };
        match (&sides.file, &sides.store) {
            (Some(_), None) => write!(f, "`{key}` changed in the file, and is gone from the store"),
            (None, Some(_)) => write!(f, "`{key}` is gone from the file, and changed in the store"),
            (file, store) if says_the_same(file.as_ref(), store.as_ref()) => write!(
                f,
                "`{key}` says the same, and stands at `{}` by the file and at `{}` by the store",
                Shown(state(Side::File)),
                Shown(state(Side::Store))
            ),
            _ => write!(
                f,
                "`{key}` says one thing in the file and another in the store"
            ),
        }
    }
}

/// A conflict in the queue: the sheet it is in, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
    /// The sheet.
    pub sheet: Sheet,
    /// What is in conflict.
    pub conflict: Conflict,
}

/// What someone chose for a message in conflict
/// ([`Hybrid::choose`](crate::Hybrid::choose)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// What one side holds, standing where it stands there.
    Side(Side),
    /// A message written anew, or none to take it out, and where it stands,
    /// as the workflow lets its writer.
    Message(Box<Unit>),
}

/// A choice that is not one for its conflict: a standing for a message, or
/// a message for a standing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch;

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a conflict of where a translation stands is settled with a standing, and one of a \
             message with a message",
        )
    }
}

impl std::error::Error for Mismatch {}

impl Queued {
    /// Whether this is `found` again: the same in every way, but for when a
    /// move read from a file was found.
    pub(crate) fn is_still(&self, found: &Self) -> bool {
        let (
            Conflict::Message {
                sides, standings, ..
            },
            Conflict::Message {
                sides: now,
                standings: stand,
                ..
            },
        ) = (&self.conflict, &found.conflict)
        else {
            return self == found;
        };
        let same = |side| alike(standings.get(side), stand.get(side));
        self.sheet == found.sheet
            && self.conflict.key() == found.conflict.key()
            && sides == now
            && [Side::Base, Side::File, Side::Store].into_iter().all(same)
    }

    /// The change to the ledger the conflict was found in, the sidecars',
    /// that has the translation stand at `now` from here: one of the
    /// standings kept, the one the file says, or another, as the workflow
    /// lets them move it. It saw every standing the conflict kept, so it is
    /// refused where someone moved the key since. Where the file said
    /// another state, the file is written to say the chosen one too, as
    /// reconciling writes it.
    ///
    /// # Errors
    ///
    /// [`Mismatch`] for a message in conflict.
    pub fn stand(&self, now: Standing) -> Result<Change, Mismatch> {
        let (key, was) = match &self.conflict {
            Conflict::State(Standings::Twice { key, kept }) => (key, kept.clone()),
            Conflict::State(Standings::Disagree { key, kept, .. }) => (key, vec![kept.clone()]),
            Conflict::Message { .. } => return Err(Mismatch),
        };
        Ok(Change {
            key: key.clone(),
            was,
            now: Some(now),
        })
    }
}

/// The conflicts listed, in order of sheet and key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Each conflict.
    pub queued: Vec<Queued>,
    /// How many records are not conflicts Reef can read: written by a later
    /// Reef, or damaged. They are left as they are.
    pub unreadable: usize,
}

/// What became of a conflict that was settled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// It left the queue.
    Done,
    /// It changed since it was seen, and is still in the queue as it is now:
    /// a sync found it again with other sides.
    Moved(Box<Queued>),
    /// It is no longer in the queue.
    Gone,
}

/// The conflict queue, in a store: a record for each key in conflict, under
/// its sheet.
///
/// A conflict is put in the queue as it is found, and replaces what was
/// there for its key: a sync that finds it again finds it as it is now. It
/// is settled in two steps, so that it is never lost: what someone chose is
/// written first ([`Queued::stand`], [`Hybrid::choose`](crate::Hybrid::choose)),
/// conditional on what they saw, and then the conflict is taken out ([`Queue::settle`]), only where it is
/// still what they saw.
///
/// The queue is read whole, as it is listed by sheet and key: a store's
/// pages follow an order of its own.
#[derive(Debug, Clone)]
pub struct Queue<K> {
    records: Records<K>,
    space: Space,
}

impl<K: Kv> Queue<K> {
    /// The conflicts of the project `space`, in `kv`.
    pub const fn new(kv: K, space: Space) -> Self {
        Self {
            records: Records::new(kv),
            space,
        }
    }

    /// Puts `queued` in the queue, in place of what was there for its key.
    ///
    /// # Errors
    ///
    /// The store failed.
    pub async fn put(&self, queued: &Queued) -> Result<(), RecordError> {
        let key = self.space.conflict(&queued.sheet, queued.conflict.key());
        self.records.keep(&key, queued).await
    }

    /// Every conflict.
    ///
    /// # Errors
    ///
    /// The store failed.
    pub async fn all(&self) -> Result<Listing, RecordError> {
        self.listed(&self.space.all(Kind::Conflict)).await
    }

    /// The conflicts of `sheet`.
    ///
    /// # Errors
    ///
    /// The store failed.
    pub async fn of(&self, sheet: &Sheet) -> Result<Listing, RecordError> {
        self.listed(&self.space.sheet(Kind::Conflict, sheet)).await
    }

    async fn listed(&self, prefix: &[String]) -> Result<Listing, RecordError> {
        let listed = self.records.all::<Queued>(prefix).await?;
        let mut queued: Vec<Queued> = listed.records.into_iter().map(|(_, q)| q).collect();
        queued.sort_by(|a, b| (&a.sheet, a.conflict.key()).cmp(&(&b.sheet, b.conflict.key())));
        Ok(Listing {
            queued,
            unreadable: listed.unreadable.len(),
        })
    }

    /// Takes `seen` out of the queue, once what was chosen for it is
    /// written, where it is still as it was seen.
    ///
    /// # Errors
    ///
    /// The store failed.
    pub async fn settle(&self, seen: &Queued) -> Result<Settled, RecordError> {
        let key = self.space.conflict(&seen.sheet, seen.conflict.key());
        let mut settled = Settled::Gone;
        let step = |held: Option<Queued>| match held {
            Some(held) if held == *seen => {
                settled = Settled::Done;
                Made::Remove
            }
            Some(held) => {
                settled = Settled::Moved(Box::new(held));
                Made::Leave
            }
            None => {
                settled = Settled::Gone;
                Made::Leave
            }
        };
        self.records.update(&key, step).await?;
        Ok(settled)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    locale: String,
    path: String,
    conflict: WireConflict,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
enum WireConflict {
    /// Each standing as its sidecar line.
    Twice { key: String, kept: Vec<String> },
    Disagree {
        key: String,
        kept: String,
        file: String,
    },
    Message {
        key: String,
        base: Option<WireMessage>,
        file: Option<WireMessage>,
        store: Option<WireMessage>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base_stands: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file_stands: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        store_stands: Option<String>,
    },
}

/// The standing of `key` that the sidecar line `line` holds.
fn standing(key: &Key, line: &str) -> Result<Standing, Unfit> {
    let unfit = || Unfit::new("a conflict's standing is not one Reef writes");
    let sidecar = Sidecar::parse(line).map_err(|_| unfit())?;
    let mut kept = sidecar.kept();
    match (kept.standings.remove(key), kept.standings.is_empty()) {
        (Some(standing), true) => Ok(standing),
        _ => Err(unfit()),
    }
}

/// Kept as JSON, each standing as its sidecar writes it.
impl Record for Queued {
    fn to_bytes(&self) -> Result<Vec<u8>, Unfit> {
        let message = |held: &Option<Held>| held.as_ref().map(WireMessage::of);
        let conflict = match &self.conflict {
            Conflict::State(Standings::Twice { key, kept }) => WireConflict::Twice {
                key: key.as_str().to_owned(),
                kept: kept.iter().map(|kept| encode(key, kept)).collect(),
            },
            Conflict::State(Standings::Disagree { key, kept, file }) => WireConflict::Disagree {
                key: key.as_str().to_owned(),
                kept: encode(key, kept),
                file: file.as_str().to_owned(),
            },
            Conflict::Message {
                key,
                sides,
                standings,
            } => {
                let line = |stands: &Option<Standing>| stands.as_ref().map(|one| encode(key, one));
                WireConflict::Message {
                    key: key.as_str().to_owned(),
                    base: message(&sides.base),
                    file: message(&sides.file),
                    store: message(&sides.store),
                    base_stands: line(&standings.base),
                    file_stands: line(&standings.file),
                    store_stands: line(&standings.store),
                }
            }
        };
        let wire = Wire {
            locale: self.sheet.locale.to_string(),
            path: self.sheet.path.clone(),
            conflict,
        };
        serde_json::to_vec(&wire).map_err(Unfit::new)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Unfit> {
        let wire: Wire = serde_json::from_slice(bytes)
            .map_err(|_| Unfit::new("a conflict is not JSON as Reef writes one"))?;
        let locale: Locale = wire
            .locale
            .parse()
            .map_err(|_| Unfit::new("a conflict's locale is no language tag"))?;
        let message = |held: Option<WireMessage>| held.map(WireMessage::read);
        let conflict = match wire.conflict {
            WireConflict::Twice { key, kept } => {
                let key = Key::new(key);
                let kept = kept.iter().map(|line| standing(&key, line));
                let kept = kept.collect::<Result<_, _>>()?;
                Conflict::State(Standings::Twice { key, kept })
            }
            WireConflict::Disagree { key, kept, file } => {
                let key = Key::new(key);
                let kept = standing(&key, &kept)?;
                let file = State::new(file);
                Conflict::State(Standings::Disagree { key, kept, file })
            }
            WireConflict::Message {
                key,
                base,
                file,
                store,
                base_stands,
                file_stands,
                store_stands,
            } => {
                let key = Key::new(key);
                let read =
                    |line: Option<String>| line.map(|line| standing(&key, &line)).transpose();
                Conflict::Message {
                    sides: Sides {
                        base: message(base),
                        file: message(file),
                        store: message(store),
                    },
                    standings: Box::new(Sides {
                        base: read(base_stands)?,
                        file: read(file_stands)?,
                        store: read(store_stands)?,
                    }),
                    key,
                }
            }
        };
        let sheet = Sheet {
            path: wire.path,
            locale,
        };
        Ok(Self { sheet, conflict })
    }
}
