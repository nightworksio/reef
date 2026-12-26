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
}

/// As a state sidecar writes it: `person:ana`, `engine:deepl` or `reef`.
impl fmt::Display for By {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Person(id) => write!(f, "person:{id}"),
            Self::Engine(id) => write!(f, "engine:{id}"),
            Self::Reef => f.write_str("reef"),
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

    /// Who wrote its translation, as far as Reef knows: its author, and
    /// otherwise who made its last move, unless that was Reef, which writes
    /// no translation.
    #[must_use]
    pub fn writer(&self) -> Option<&By> {
        let mover = self.by.as_ref().filter(|by| **by != By::Reef);
        self.author.as_ref().or(mover)
    }

    /// Whether the source has moved since the translation was made: its
    /// fingerprint is now `source`.
    #[must_use]
    pub fn is_behind(&self, source: &Fingerprint) -> bool {
        self.fingerprint.as_ref().is_some_and(|then| then != source)
    }
}
