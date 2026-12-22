//! Names made from keys and arguments, each of which must name one thing.
//!
//! `lunarlight-codegen` cases a name and keeps it clear of the words a
//! language reserves. Two keys may still give one name (`a.b` and `a_b` are
//! both `A_B`), and a key without an ASCII letter or digit gives none. A
//! generator would number the second; until `lunarlight-codegen` does that,
//! Reef names them and writes nothing (`LUNARLIGHT-ADDITIONS.md`).

use std::collections::BTreeMap;
use std::fmt;

use lunarlight_codegen::{Casing, Language, Place};

/// Why a file cannot be written: what is named, and cannot be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Naming {
    /// A text that holds no ASCII letter or digit gives no name.
    Nameless {
        /// The language.
        language: Language,
        /// What it would have named: "the key `…`".
        what: String,
    },
    /// Several texts give one name.
    Same {
        /// The language.
        language: Language,
        /// The name.
        name: String,
        /// What each would have named.
        what: Vec<String>,
    },
    /// A name the language keeps for itself.
    Reserved {
        /// The language.
        language: Language,
        /// The name.
        name: String,
    },
}

impl fmt::Display for Naming {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nameless { language, what } => {
                write!(f, "{what} gives no name in {}", spoken(*language))
            }
            Self::Same {
                language,
                name,
                what,
            } => write!(
                f,
                "{} are each `{name}` in {}",
                what.join(" and "),
                spoken(*language)
            ),
            Self::Reserved { language, name } => {
                write!(f, "`{name}` is a word {} keeps", spoken(*language))
            }
        }
    }
}

impl std::error::Error for Naming {}

/// The language as a reader calls it.
fn spoken(language: Language) -> &'static str {
    if language == Language::Php {
        "PHP"
    } else {
        "Rust"
    }
}

/// Names in one scope of one language, each given to one thing.
pub(crate) struct Names {
    language: Language,
    casing: Casing,
    place: Place,
    /// Each name, with what it names.
    given: BTreeMap<String, Vec<String>>,
    /// What gives no name.
    nameless: Vec<String>,
}

impl Names {
    /// Names of `language`, in `casing`, for `place`.
    pub(crate) fn new(language: Language, casing: Casing, place: Place) -> Self {
        Self {
            language,
            casing,
            place,
            given: BTreeMap::new(),
            nameless: Vec::new(),
        }
    }

    /// The name `text` gives, for `what`, as "the key `a.b`" says it. Empty
    /// where it gives none, which [`Names::check`] then says.
    pub(crate) fn name(&mut self, text: &str, what: String) -> String {
        let Some(name) = self.language.identifier(text, self.casing, self.place) else {
            self.nameless.push(what);
            return String::new();
        };
        self.given.entry(name.clone()).or_default().push(what);
        name
    }

    /// Adds what is wrong with the names given into `wrong`.
    pub(crate) fn check(self, wrong: &mut Vec<Naming>) {
        let language = self.language;
        wrong.extend(
            self.nameless
                .into_iter()
                .map(|what| Naming::Nameless { language, what }),
        );
        wrong.extend(
            self.given
                .into_iter()
                .filter(|(_, what)| what.len() > 1)
                .map(|(name, what)| Naming::Same {
                    language,
                    name,
                    what,
                }),
        );
    }
}
