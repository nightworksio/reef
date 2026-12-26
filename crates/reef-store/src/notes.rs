//! What people said of a message, and what was done to it: its comments
//! and its history, kept in the store beside where it stands, in every
//! truth mode.
//!
//! Each is one record for each message, a comment or an event appended to
//! it by a conditional write, so that two people who comment at once both
//! keep theirs.

use jiff::Timestamp;
use lunarlight_store::{Change, Kv, Record, RecordError, Records, Unfit};
use reef_model::Key;
use reef_workflow::Sheet;
use serde::{Deserialize, Serialize};

use crate::{Kind, Space};

/// What someone said of a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comment {
    /// Who said it, as the editor's sign-in knows them.
    pub by: String,
    /// When.
    pub at: Timestamp,
    /// What they said.
    pub text: String,
}

/// What was done to a message: where it moved, by whom and when, and
/// whether its text was written then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// Who did it, as a state sidecar records them: `person:<id>` or
    /// `engine:<id>`.
    pub by: String,
    /// When.
    pub at: Timestamp,
    /// Where it stands after.
    pub state: String,
    /// Whether its text was written, and not only moved.
    pub wrote: bool,
}

/// The records of one kind of a message, in their order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
struct Said<T>(Vec<T>);

impl<T: Serialize + for<'de> Deserialize<'de>> Record for Said<T> {
    fn to_bytes(&self) -> Result<Vec<u8>, Unfit> {
        serde_json::to_vec(self).map_err(Unfit::new)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Unfit> {
        serde_json::from_slice(bytes).map_err(Unfit::new)
    }
}

/// The comments and the history of a project's messages, in a store.
#[derive(Debug, Clone)]
pub struct Notes<K> {
    records: Records<K>,
    space: Space,
}

impl<K: Kv> Notes<K> {
    /// The comments and history of the project `space`, in `kv`.
    pub const fn new(kv: K, space: Space) -> Self {
        Self {
            records: Records::new(kv),
            space,
        }
    }

    /// What was said of `key` in `sheet`, the first first.
    ///
    /// # Errors
    ///
    /// The store failed, or what it holds does not read.
    pub async fn comments(&self, sheet: &Sheet, key: &Key) -> Result<Vec<Comment>, RecordError> {
        self.read(Kind::Comment, sheet, key).await
    }

    /// Adds `comment` to what was said of `key` in `sheet`, and answers
    /// every comment then.
    ///
    /// # Errors
    ///
    /// The store failed, or what it holds does not read.
    pub async fn comment(
        &self,
        sheet: &Sheet,
        key: &Key,
        comment: Comment,
    ) -> Result<Vec<Comment>, RecordError> {
        self.append(Kind::Comment, sheet, key, comment).await
    }

    /// What was done to `key` in `sheet`, the first first.
    ///
    /// # Errors
    ///
    /// The store failed, or what it holds does not read.
    pub async fn history(&self, sheet: &Sheet, key: &Key) -> Result<Vec<Event>, RecordError> {
        self.read(Kind::History, sheet, key).await
    }

    /// Adds `event` to what was done to `key` in `sheet`, and answers every
    /// event then.
    ///
    /// # Errors
    ///
    /// The store failed, or what it holds does not read.
    pub async fn record(
        &self,
        sheet: &Sheet,
        key: &Key,
        event: Event,
    ) -> Result<Vec<Event>, RecordError> {
        self.append(Kind::History, sheet, key, event).await
    }

    async fn read<T: Serialize + for<'de> Deserialize<'de>>(
        &self,
        kind: Kind,
        sheet: &Sheet,
        key: &Key,
    ) -> Result<Vec<T>, RecordError> {
        let at = self.space.message(kind, sheet, key);
        let said: Option<Said<T>> = self.records.get(&at).await?;
        Ok(said.map(|said| said.0).unwrap_or_default())
    }

    async fn append<T: Clone + Serialize + for<'de> Deserialize<'de>>(
        &self,
        kind: Kind,
        sheet: &Sheet,
        key: &Key,
        one: T,
    ) -> Result<Vec<T>, RecordError> {
        let at = self.space.message(kind, sheet, key);
        let mut kept = Vec::new();
        let step = |held: Option<Said<T>>| {
            let mut said = held.map(|held| held.0).unwrap_or_default();
            said.push(one.clone());
            kept.clone_from(&said);
            Change::Keep(Said(said))
        };
        self.records.update(&at, step).await?;
        Ok(kept)
    }
}
