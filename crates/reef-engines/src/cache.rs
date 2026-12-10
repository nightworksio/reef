//! What an engine answered, kept so nothing is paid for twice.
//!
//! An answer is kept under a hash of everything that made it: the payload's
//! own hash (the message, its context and the plan that assembled it), the
//! engine's id and version (its model, its API, the settings that change an
//! answer) and the earlier attempt it reviewed, as it was sent. Only proposals are kept,
//! never an error, and every proposal is checked again when it is taken
//! from here, so a stricter `reef.toml` holds an old answer to its rules.
//!
//! [`Jsonl`] reads and writes no file: it is handed the text of
//! `.reef/cache/engines.jsonl` and answers the lines to add to it, so a
//! Worker can keep the same cache in its store.

use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::future::Future;
use std::sync::{Mutex, MutexGuard, PoisonError};

use reef_context::Payload;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::proposal::{Attempt, Proposal, Said};
use crate::wire::awaited;

/// Where answers are kept.
pub trait Cache: Sync {
    /// The proposal kept under `key`, if there is one.
    fn get(&self, key: &str) -> impl Future<Output = Option<Proposal>> + Send;

    /// Keeps `proposal` under `key`.
    fn put(&self, key: &str, proposal: &Proposal) -> impl Future<Output = ()> + Send;
}

/// The key an engine's answer to `payload` is kept under.
#[must_use]
pub fn key(payload: &Payload, engine: &str, version: &str, draft: Option<&Attempt>) -> String {
    let mut hash = Sha256::new();
    // Each part goes in after its length, so that no two keys are the same
    // bytes.
    let mut add = |text: &str| {
        hash.update((text.len() as u64).to_le_bytes());
        hash.update(text);
    };
    // The number goes up when the words a message is put in change, so an
    // answer to the old ones is not taken for one to the new.
    add("reef-engines 2");
    add(&payload.hash());
    add(engine);
    add(version);
    if let Some(draft) = draft {
        add(&draft.shown().len().to_string());
        for (when, text) in draft.shown() {
            add(when.as_str());
            add(text.as_str());
        }
        for problem in draft.told() {
            add(problem.as_str());
        }
    }
    hash.finalize().iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// A cache that lasts as long as the process: the preset where nothing is
/// kept, and for tests.
#[derive(Debug, Default)]
pub struct InMemory(Mutex<BTreeMap<String, Proposal>>);

impl InMemory {
    fn held(&self) -> MutexGuard<'_, BTreeMap<String, Proposal>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many answers it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.held().len()
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.held().is_empty()
    }
}

impl Cache for InMemory {
    fn get(&self, key: &str) -> impl Future<Output = Option<Proposal>> + Send {
        awaited(move || self.held().get(key).cloned())
    }

    fn put(&self, key: &str, proposal: &Proposal) -> impl Future<Output = ()> + Send {
        awaited(move || {
            self.held().insert(key.to_owned(), proposal.clone());
        })
    }
}

/// A cache kept as lines of JSON, one per answer, which are only ever added
/// to. A later line for a key takes the place of an earlier one.
#[derive(Debug, Default)]
pub struct Jsonl {
    held: InMemory,
    fresh: Mutex<String>,
}

/// One line of a [`Jsonl`] cache.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    key: String,
    engine: String,
    texts: Vec<Said>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confidence: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// A line of a cache that does not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheError {
    /// The line, counted from one.
    pub line: usize,
    /// What is wrong with it.
    pub what: String,
}

impl fmt::Display for CacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

impl std::error::Error for CacheError {}

impl Jsonl {
    /// The cache the lines of `text` hold.
    ///
    /// # Errors
    ///
    /// The first line that is not an answer, by its number. A blank line is
    /// passed over.
    pub fn read(text: &str) -> Result<Self, CacheError> {
        let cache = Self::default();
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let read: Line = serde_json::from_str(line).map_err(|error| CacheError {
                line: index + 1,
                what: error.to_string(),
            })?;
            let proposal = Proposal {
                engine: read.engine,
                texts: read.texts,
                confidence: read.confidence,
                note: read.note,
            };
            cache.held.held().insert(read.key, proposal);
        }
        Ok(cache)
    }

    /// The lines kept since it was read, to add to the end of its file.
    #[must_use]
    pub fn fresh(&self) -> String {
        self.written().clone()
    }

    fn written(&self) -> MutexGuard<'_, String> {
        self.fresh.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Cache for Jsonl {
    async fn get(&self, key: &str) -> Option<Proposal> {
        self.held.get(key).await
    }

    async fn put(&self, key: &str, proposal: &Proposal) {
        let line = Line {
            key: key.to_owned(),
            engine: proposal.engine.clone(),
            texts: proposal.texts.clone(),
            confidence: proposal.confidence,
            note: proposal.note.clone(),
        };
        // Strings and numbers always serialise.
        let line = serde_json::to_string(&line).unwrap_or_default();
        let _ = writeln!(self.written(), "{line}");
        self.held.put(key, proposal).await;
    }
}
