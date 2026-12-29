//! The messages of `store` truth, a record for each sheet.

use std::collections::BTreeMap;
use std::fmt;

use lunarlight_shown::Shown;
use lunarlight_store::{Change as Made, Kv, Record, RecordError, Records, Unfit};
use reef_model::{Catalog, Entry, Fingerprint, Key, Message, Syntax, Variant, When};
use reef_workflow::Sheet;
use serde::{Deserialize, Serialize};

use crate::space::{Kind, Space};

/// One message as the store keeps it: what a catalog's entry says of it.
///
/// Its state is the ledger's, and where the code uses it a scan's, so
/// neither is here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// Its text, every variant of it.
    pub message: Message,
    /// What the catalog tells translators about it.
    pub description: Option<String>,
}

impl Held {
    /// What `entry` says of its message.
    #[must_use]
    pub fn of(entry: &Entry) -> Self {
        Self {
            message: entry.message.clone(),
            description: entry.description.clone(),
        }
    }

    /// The message as the entry of `key`, for a format to write.
    #[must_use]
    pub fn entry(&self, key: Key) -> Entry {
        Entry {
            key,
            message: self.message.clone(),
            description: self.description.clone(),
            state: None,
            references: Vec::new(),
        }
    }

    /// What it is compared by: the fingerprint of the message whole, every
    /// variant and its description, as a source's is taken. Its key is not
    /// in it.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint::of(&self.entry(Key::new("")))
    }
}

/// What the store holds of one sheet: each of its messages, by key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stored {
    /// Its messages.
    pub messages: BTreeMap<Key, Held>,
}

impl Stored {
    /// What `catalog` holds.
    #[must_use]
    pub fn of(catalog: &Catalog) -> Self {
        let messages = catalog.entries.iter();
        let messages = messages.map(|entry| (entry.key.clone(), Held::of(entry)));
        Self {
            messages: messages.collect(),
        }
    }

    /// The edits that make this into `to`, each knowing what it changes.
    #[must_use]
    pub fn edits(&self, to: &Self) -> Vec<Edit> {
        let keys = self.messages.keys().chain(to.messages.keys());
        let keys: std::collections::BTreeSet<&Key> = keys.collect();
        keys.into_iter()
            .filter_map(|key| {
                let (was, now) = (self.messages.get(key), to.messages.get(key));
                (was != now).then(|| Edit {
                    key: key.clone(),
                    was: was.cloned(),
                    now: now.cloned(),
                })
            })
            .collect()
    }

    /// The keys of `edits` that do not know what is held: an edit names
    /// what it saw, and that is not what is there now. Edits are taken in
    /// turn, so a second edit of a key knows what the first made of it.
    #[must_use]
    pub fn stale(&self, edits: &[Edit]) -> Vec<Key> {
        let mut now: BTreeMap<&Key, Option<&Held>> = BTreeMap::new();
        let mut stale = Vec::new();
        for edit in edits {
            let held = now
                .get(&edit.key)
                .copied()
                .unwrap_or_else(|| self.messages.get(&edit.key));
            if held != edit.was.as_ref() && !stale.contains(&edit.key) {
                stale.push(edit.key.clone());
            }
            now.insert(&edit.key, edit.now.as_ref());
        }
        stale
    }

    /// What is held once `edits` are made, in turn.
    pub fn apply(&mut self, edits: &[Edit]) {
        for edit in edits {
            match &edit.now {
                Some(now) => self.messages.insert(edit.key.clone(), now.clone()),
                None => self.messages.remove(&edit.key),
            };
        }
    }
}

/// A change to one message of a sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// Its key.
    pub key: Key,
    /// What its writer saw held: nothing for a key that was not there. The
    /// edit is refused where that is no longer so.
    pub was: Option<Held>,
    /// What it holds now: nothing for a message taken out.
    pub now: Option<Held>,
}

/// Why the messages of a sheet were not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetError {
    /// The store failed, or holds what is not a sheet.
    Store(RecordError),
    /// These keys changed since the edits were made: nothing was written.
    Stale(Vec<Key>),
}

impl fmt::Display for SheetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(error) => write!(f, "the messages cannot be reached: {error}"),
            Self::Stale(keys) => {
                let keys: Vec<String> = keys
                    .iter()
                    .map(|key| format!("`{}`", Shown(key.as_str())))
                    .collect();
                write!(
                    f,
                    "{} changed since; nothing was written, so look at them as they are now",
                    keys.join(", ")
                )
            }
        }
    }
}

impl std::error::Error for SheetError {}

/// The messages of every sheet, in a store: a [`Stored`] for each.
///
/// One record for each sheet makes a write of many messages one conditional
/// write, as [`StoreLedger`](crate::StoreLedger)'s is.
#[derive(Debug, Clone)]
pub struct Sheets<K> {
    records: Records<K>,
    space: Space,
}

impl<K: Kv> Sheets<K> {
    /// The sheets of the project `space`, in `kv`.
    pub const fn new(kv: K, space: Space) -> Self {
        Self {
            records: Records::new(kv),
            space,
        }
    }

    /// What is held of `sheet`: nothing for a sheet never written.
    ///
    /// # Errors
    ///
    /// The store failed, or holds what is not a sheet.
    pub async fn read(&self, sheet: &Sheet) -> Result<Stored, RecordError> {
        let key = self.space.sheet(Kind::Sheet, sheet);
        Ok(self.records.get(&key).await?.unwrap_or_default())
    }

    /// Makes `edits` to `sheet`'s messages, whole or not at all.
    ///
    /// # Errors
    ///
    /// The store failed, or an edit does not know what is held
    /// ([`SheetError::Stale`]). Then nothing is written.
    pub async fn write(&self, sheet: &Sheet, edits: &[Edit]) -> Result<(), SheetError> {
        let key = self.space.sheet(Kind::Sheet, sheet);
        let mut stale = Vec::new();
        let step = |held: Option<Stored>| {
            let mut held = held.unwrap_or_default();
            stale = held.stale(edits);
            if !stale.is_empty() {
                return Made::Leave;
            }
            let before = held.clone();
            held.apply(edits);
            if held == before {
                Made::Leave
            } else if held.messages.is_empty() {
                Made::Remove
            } else {
                Made::Keep(held)
            }
        };
        self.records
            .update(&key, step)
            .await
            .map_err(SheetError::Store)?;
        if stale.is_empty() {
            Ok(())
        } else {
            Err(SheetError::Stale(stale))
        }
    }
}

/// A sheet as JSON: its messages in order of key.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wire {
    messages: Vec<WireHeld>,
}

impl Wire {
    pub(crate) fn of(stored: &Stored) -> Self {
        let messages = stored.messages.iter();
        let messages = messages.map(|(key, held)| WireHeld::of(key, held));
        Self {
            messages: messages.collect(),
        }
    }

    pub(crate) fn read(self) -> Result<Stored, Unfit> {
        let mut stored = Stored::default();
        for held in self.messages {
            let (key, held) = held.read();
            if stored.messages.insert(key, held).is_some() {
                return Err(Unfit::new("a sheet holds a key twice"));
            }
        }
        Ok(stored)
    }
}

/// That a sheet is not JSON as Reef writes one: where, and never what, as a
/// message may quote anything.
pub(crate) fn misread(error: &serde_json::Error) -> Unfit {
    Unfit::new(format_args!(
        "a sheet is not JSON as Reef writes one, at line {} column {}",
        error.line(),
        error.column()
    ))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireHeld {
    key: String,
    syntax: WireSyntax,
    variants: Vec<WireVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

/// A message as JSON, without its key.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WireMessage {
    syntax: WireSyntax,
    variants: Vec<WireVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum WireSyntax {
    Plain,
    Icu,
    Mf2,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireVariant {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    when: Vec<WireWhen>,
    text: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
enum WireWhen {
    Plural(String),
    Ordinal(String),
    Count { from: Option<i64>, to: Option<i64> },
    Is { what: String, value: String },
}

impl WireMessage {
    pub(crate) fn of(held: &Held) -> Self {
        let variants = held.message.variants.iter().map(|variant| WireVariant {
            when: variant.when.iter().map(WireWhen::of).collect(),
            text: variant.text.clone(),
        });
        Self {
            syntax: match held.message.syntax {
                Syntax::Plain => WireSyntax::Plain,
                Syntax::Icu => WireSyntax::Icu,
                Syntax::Mf2 => WireSyntax::Mf2,
            },
            variants: variants.collect(),
            description: held.description.clone(),
        }
    }

    pub(crate) fn read(self) -> Held {
        let variants = self.variants.into_iter().map(|variant| Variant {
            when: variant.when.into_iter().map(WireWhen::read).collect(),
            text: variant.text,
        });
        let message = Message {
            syntax: match self.syntax {
                WireSyntax::Plain => Syntax::Plain,
                WireSyntax::Icu => Syntax::Icu,
                WireSyntax::Mf2 => Syntax::Mf2,
            },
            variants: variants.collect(),
        };
        Held {
            message,
            description: self.description,
        }
    }
}

impl WireHeld {
    fn of(key: &Key, held: &Held) -> Self {
        let WireMessage {
            syntax,
            variants,
            description,
        } = WireMessage::of(held);
        Self {
            key: key.as_str().to_owned(),
            syntax,
            variants,
            description,
        }
    }

    fn read(self) -> (Key, Held) {
        let message = WireMessage {
            syntax: self.syntax,
            variants: self.variants,
            description: self.description,
        };
        (Key::new(self.key), message.read())
    }
}

impl WireWhen {
    fn of(when: &When) -> Self {
        match when {
            When::Plural(category) => Self::Plural(category.clone()),
            When::Ordinal(category) => Self::Ordinal(category.clone()),
            When::Count { from, to } => Self::Count {
                from: *from,
                to: *to,
            },
            When::Is { what, value } => Self::Is {
                what: what.clone(),
                value: value.clone(),
            },
        }
    }

    fn read(self) -> When {
        match self {
            Self::Plural(category) => When::Plural(category),
            Self::Ordinal(category) => When::Ordinal(category),
            Self::Count { from, to } => When::Count { from, to },
            Self::Is { what, value } => When::Is { what, value },
        }
    }
}

/// Kept as JSON, its messages in order of key.
impl Record for Stored {
    fn to_bytes(&self) -> Result<Vec<u8>, Unfit> {
        serde_json::to_vec(&Wire::of(self)).map_err(Unfit::new)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Unfit> {
        let wire: Wire = serde_json::from_slice(bytes).map_err(|error| misread(&error))?;
        wire.read()
    }
}
