//! Who moves a translation, and where it stands after.

use std::fmt;

use jiff::Timestamp;
use reef_model::{Fingerprint, Role, State};

/// Who moves a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// A person, with the roles they hold in the translation's locale.
    Person {
        /// Who they are, as the editor's sign-in knows them.
        id: String,
        /// Their roles in this locale.
        roles: Vec<Role>,
    },
    /// An engine, by its id in `reef.toml`. It holds no role, so it makes
    /// only the transitions that need none.
    Engine(String),
}

impl Actor {
    /// What a state sidecar records the actor as.
    #[must_use]
    pub fn by(&self) -> By {
        match self {
            Self::Person { id, .. } => By::Person(id.clone()),
            Self::Engine(id) => By::Engine(id.clone()),
        }
    }
}

/// Who made a translation's last move.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum By {
    /// A person, by their id.
    Person(String),
    /// An engine, by its id.
    Engine(String),
    /// Reef itself, when the source changed.
    Reef,
    /// Someone Reef cannot name: who wrote a text changed in its catalog
    /// outside Reef, or one found there that nobody saved in Reef. Only an
    /// author is unknown, and every move keeps it, until a person or an
    /// engine writes the text in Reef.
    Unknown,
}

/// As a state sidecar writes it: `person:ana`, `engine:deepl`, `reef` or
/// `unknown`.
impl fmt::Display for By {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Person(id) => write!(f, "person:{id}"),
            Self::Engine(id) => write!(f, "engine:{id}"),
            Self::Reef => f.write_str("reef"),
            Self::Unknown => f.write_str("unknown"),
        }
    }
}

/// Where one translation stands: what a state sidecar keeps for each key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// Its state.
    pub state: State,
    /// The source's fingerprint when it was translated or last moved on.
    /// Without one, as for a missing translation or one read from a file
    /// that keeps none, its source is not known to have changed.
    pub fingerprint: Option<Fingerprint>,
    /// Who made its last move, where that is known.
    pub by: Option<By>,
    /// Who wrote its translation, where that is known and is not who made
    /// its last move: a move keeps the text, and the one who wrote it may
    /// not make a move that needs someone else.
    pub author: Option<By>,
    /// The fingerprint of its text when Reef last knew who wrote it
    /// ([`Fingerprint::of_message`]). A text in its catalog that is not this
    /// one was changed outside Reef, by someone Reef cannot name. Without
    /// one, as in a record an older Reef wrote, no such change is told.
    pub text: Option<Fingerprint>,
    /// When, where that is known.
    pub at: Option<Timestamp>,
}

impl Standing {
    /// A message that has no translation.
    #[must_use]
    pub fn missing() -> Self {
        Self {
            state: State::new(State::MISSING),
            fingerprint: None,
            by: None,
            author: None,
            text: None,
            at: None,
        }
    }

    /// Where a message stands whose place in a new file holds its source's
    /// text, `source`, until it is translated.
    #[must_use]
    pub fn copied(source: Fingerprint) -> Self {
        Self {
            fingerprint: Some(source),
            by: Some(By::Reef),
            ..Self::missing()
        }
    }

    /// Whether this records a text Reef [`copied`](Self::copied) from its
    /// source, and no translation. A message whose text is not the one copied
    /// any more was written by somebody since, whom this does not know.
    #[must_use]
    pub fn is_copy(&self) -> bool {
        let source = self.fingerprint.clone();
        source.is_some_and(|source| *self == Self::copied(source))
    }

    /// Who wrote its translation, as far as Reef knows: its author, and
    /// otherwise who made its last move, unless that was Reef, which writes
    /// no translation.
    #[must_use]
    pub fn writer(&self) -> Option<&By> {
        let mover = self.by.as_ref().filter(|by| **by != By::Reef);
        self.author.as_ref().or(mover)
    }

    /// Who wrote its text, as a move `mover` makes keeps it: its writer
    /// where that is not the mover; [`By::Unknown`] where it is
    /// [`translated`](Self::translated) and Reef knows no writer; nobody
    /// where it is the mover's own, or there is no translation. A mover not known, as a move followed from a file, is
    /// nobody's.
    #[must_use]
    pub fn kept_author(&self, mover: Option<&By>) -> Option<By> {
        match self.writer() {
            Some(writer) if Some(writer) == mover => None,
            Some(writer) => Some(writer.clone()),
            None if self.translated() => Some(By::Unknown),
            None => None,
        }
    }

    /// Whether there is a translation: its record keeps a text, which Reef
    /// keeps of a text that is not empty alone, whatever state a format
    /// reads it in (xcstrings reads `new` as `missing`); or, for a record an
    /// older Reef wrote, which keeps none, it stands anywhere but `missing`.
    #[must_use]
    pub fn translated(&self) -> bool {
        self.text.is_some() || self.state.as_str() != State::MISSING
    }

    /// Whether Reef cannot name who wrote its translation: there is one,
    /// and its writer is [`By::Unknown`] or not known at all, or its record
    /// keeps no `text`, so that the one there may not be the one its writer
    /// wrote.
    #[must_use]
    pub fn unattributed(&self) -> bool {
        let unknown = matches!(self.writer(), None | Some(By::Unknown));
        self.translated() && (unknown || self.text.is_none())
    }

    /// Whether the source has moved since the translation was made: its
    /// fingerprint is now `source`.
    #[must_use]
    pub fn is_behind(&self, source: &Fingerprint) -> bool {
        self.fingerprint.as_ref().is_some_and(|then| then != source)
    }
}
