//! A draft kept until it is saved, so that no text somebody typed is lost
//! with the page they typed it in.
//!
//! What is typed is kept twice. The page holds it as long as it is open, so
//! that somebody who goes to another message and back finds it as they left
//! it. The browser keeps it in its storage from shortly after they pause, so
//! that a page that was closed offers it back when its message is opened
//! again: beside the text there is now, and into its place only when they
//! say so.
//!
//! A comment somebody began is held by the page as well, and by it alone.
//!
//! In the storage is a draft and nothing else, under the id of who typed it,
//! the language, the catalog and the key: its texts, and the version of the
//! message they were typed against, which is a hash. It goes when a save of
//! it landed, when it is discarded, and with every other of the same person
//! as they sign out.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::api::{Message, Place, Text, escaped};
use crate::draft::Draft;

/// What the name of every draft in the storage starts with, and the version
/// of how one is written.
const MARK: &str = "reef/draft/1";

/// A draft as it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Typed {
    /// The version of the message it was typed against.
    seen: String,
    /// Its texts.
    texts: Vec<Text>,
}

/// The name the draft of `who` for the message at `place` is kept under.
#[must_use]
pub fn name(who: &str, place: &Place) -> String {
    let parts = [who, &place.locale, &place.path, &place.key];
    format!("{MARK}/{}", parts.map(escaped).join("/"))
}

/// The drafts of whoever uses the page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shelf {
    /// Those typed in this page, by name.
    typed: BTreeMap<String, Typed>,
    /// The names of those the browser's storage has.
    stored: BTreeSet<String>,
    /// The comments begun and not sent, by the name of their message's
    /// draft. The page holds them, and the storage does not.
    begun: BTreeMap<String, String>,
}

/// What a message is opened with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// Nothing was typed that is not there.
    Fresh,
    /// What is kept says nothing the message does not: it goes.
    Spent,
    /// What was typed in this page stands where it was typed.
    Typed {
        /// It, over the message as it is now.
        draft: Draft,
        /// Whether the message changed since.
        moved: bool,
    },
    /// What was typed in a page that is closed is offered back.
    Offered {
        /// It, over the message as it is now.
        draft: Draft,
        /// Whether the message changed since.
        moved: bool,
    },
}

impl Shelf {
    /// The drafts of `who` that a storage has whose names are `names`: those
    /// of anybody else, and what is no draft, are left where they are.
    #[must_use]
    pub fn of(who: &str, names: impl IntoIterator<Item = String>) -> Self {
        let theirs = format!("{MARK}/{}/", escaped(who));
        let names = names.into_iter().filter(|name| name.starts_with(&theirs));
        Self {
            stored: names.collect(),
            ..Self::default()
        }
    }

    /// `draft` typed under `name`, or gone from there where it says nothing
    /// that is not saved.
    pub fn put(&mut self, name: &str, draft: &Draft) {
        if draft.changed() {
            let typed = Typed {
                seen: draft.seen.clone(),
                texts: draft.typed(),
            };
            self.typed.insert(name.to_owned(), typed);
        } else {
            self.typed.remove(name);
        }
    }

    /// What the storage is to hold under `name`: nothing where nothing is
    /// typed there.
    pub fn stored(&mut self, name: &str) -> Option<String> {
        let typed = self.typed.get(name);
        let written = typed.and_then(|typed| serde_json::to_string(typed).ok());
        if written.is_some() {
            self.stored.insert(name.to_owned());
        } else {
            self.stored.remove(name);
        }
        written
    }

    /// The draft under `name` gone, as it is discarded.
    pub fn discard(&mut self, name: &str) {
        self.typed.remove(name);
        self.stored.remove(name);
    }

    /// The draft under `name` gone, as `sent` of it was saved: unless
    /// something else was typed since. Whether it is gone.
    pub fn landed(&mut self, name: &str, sent: &Draft) -> bool {
        let mut saved = Self::default();
        saved.put(name, sent);
        let since = self.typed.get(name).map(|typed| &typed.texts);
        if since.is_some() && since != saved.typed.get(name).map(|typed| &typed.texts) {
            return false;
        }
        self.discard(name);
        true
    }

    /// `text` typed as a comment on the message whose draft has the name
    /// `name`, or none any more where it says nothing.
    pub fn begin(&mut self, name: &str, text: String) {
        if text.trim().is_empty() {
            self.begun.remove(name);
        } else {
            self.begun.insert(name.to_owned(), text);
        }
    }

    /// The comment begun on the message whose draft has the name `name`.
    #[must_use]
    pub fn begun(&self, name: &str) -> &str {
        self.begun.get(name).map_or("", String::as_str)
    }

    /// The comment `sent`, gone, unless something else was typed since.
    pub fn sent(&mut self, name: &str, sent: &str) {
        if self.begun(name) == sent {
            self.begun.remove(name);
        }
    }

    /// How many comments are begun and not sent.
    #[must_use]
    pub fn unsent(&self) -> usize {
        self.begun.len()
    }

    /// The names of every draft there is.
    #[must_use]
    pub fn names(&self) -> BTreeSet<&str> {
        let names = self.typed.keys().chain(&self.stored);
        names.map(String::as_str).collect()
    }

    /// The names of those typed in this page, which the storage may not have
    /// yet.
    #[must_use]
    pub fn typed(&self) -> Vec<String> {
        self.typed.keys().cloned().collect()
    }

    /// What `message` is opened with, whose draft has the name `name` and is
    /// `stored` in the browser's storage, where it has one. A message nobody
    /// may write now is opened as it is, and its draft stays kept.
    #[must_use]
    pub fn opened(&self, name: &str, stored: Option<&str>, message: &Message) -> Opened {
        if !message.writable {
            return Opened::Fresh;
        }
        let over = |typed: &Typed| {
            let draft = Draft::over(message, &typed.texts);
            (draft, typed.seen != message.version)
        };
        if let Some((draft, moved)) = self.typed.get(name).map(over) {
            return if draft.changed() {
                Opened::Typed { draft, moved }
            } else {
                Opened::Spent
            };
        }
        let Some(stored) = stored else {
            return Opened::Fresh;
        };
        let typed = serde_json::from_str::<Typed>(stored).ok();
        match typed.as_ref().map(over) {
            Some((draft, moved)) if draft.changed() => Opened::Offered { draft, moved },
            _ => Opened::Spent,
        }
    }
}

#[cfg(test)]
mod tests;
