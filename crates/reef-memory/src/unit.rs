//! One remembered translation, and where it came from.

use std::fmt;
use std::str::FromStr;

use jiff::Timestamp;
use lunarlight_clock::Clock;
use reef_model::{Key, Message, State};

/// A source message, its translation, and where the translation came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// The message in the memory's source language.
    pub source: Message,
    /// Its translation, in the memory's target language, written in the
    /// source's syntax.
    pub target: Message,
    /// The key it was translated for. A unit without one, as from TMX, is
    /// told apart from others with its source by its translation.
    pub key: Option<Key>,
    /// What a translator was told about it: the catalog's description, or a
    /// TMX note.
    pub note: Option<String>,
    /// Who translated it.
    pub origin: Origin,
    /// Its state in the workflow when it was remembered.
    pub state: Option<State>,
    /// When it was remembered, to the second.
    pub at: Timestamp,
}

impl Unit {
    /// What a later unit replaces it by: the same source, in the same syntax,
    /// for the same key, or with the same translation where there is no key.
    #[must_use]
    pub(crate) fn identity(&self) -> String {
        let source = crate::line::texts(&self.source);
        let place = self.key.as_ref().map_or_else(
            || format!("\u{0}{}", crate::line::texts(&self.target)),
            |key| format!("\u{1}{key}"),
        );
        format!("{:?}\u{0}{source}{place}", self.source.syntax)
    }

    /// Whether `other` says the same as this, when it was said aside.
    pub(crate) fn same(&self, other: &Self) -> bool {
        Self {
            at: other.at,
            ..self.clone()
        } == *other
    }
}

/// Now, to the second: what a unit is dated, so a memory line and a TMX date
/// say the same.
pub(crate) fn now(clock: &impl Clock) -> Timestamp {
    let now = clock.now();
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}

/// Who translated something.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// A person, by the id they signed in with when there was one.
    Human(Option<String>),
    /// The engine with this id in `reef.toml`.
    Engine(String),
    /// A file of another tool, by the tool's name.
    Import(String),
}

impl Origin {
    /// Which of two suggestions that score the same comes first: a person's,
    /// then one from another tool, then an engine's.
    pub(crate) const fn rank(&self) -> u8 {
        match self {
            Self::Human(_) => 0,
            Self::Import(_) => 1,
            Self::Engine(_) => 2,
        }
    }
}

/// Written as `human`, `human:<id>`, `engine:<id>` or `import:<tool>`.
impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Human(None) => f.write_str("human"),
            Self::Human(Some(who)) => write!(f, "human:{who}"),
            Self::Engine(id) => write!(f, "engine:{id}"),
            Self::Import(tool) => write!(f, "import:{tool}"),
        }
    }
}

impl FromStr for Origin {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if text == "human" {
            return Ok(Self::Human(None));
        }
        let made = text.split_once(':').and_then(|(kind, who)| {
            let who = who.to_owned();
            match kind {
                "human" => Some(Self::Human(Some(who))),
                "engine" => Some(Self::Engine(who)),
                "import" => Some(Self::Import(who)),
                _ => None,
            }
        });
        made.ok_or_else(|| {
            format!("`{text}` is no origin; write `human`, `human:<id>`, `engine:<id>` or `import:<tool>`")
        })
    }
}

/// What is known of a translation besides its text, when it is learned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    /// Who translated it.
    pub origin: Origin,
    /// The key it was translated for.
    pub key: Option<Key>,
    /// What a translator was told about it.
    pub note: Option<String>,
    /// Its state in the workflow.
    pub state: Option<State>,
}

impl Provenance {
    /// A translation by `origin`, with nothing else known.
    #[must_use]
    pub fn by(origin: Origin) -> Self {
        Self {
            origin,
            key: None,
            note: None,
            state: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_is_written_as_it_is_read() {
        let origins = [
            (Origin::Human(None), "human"),
            (Origin::Human(Some("ana".to_owned())), "human:ana"),
            (Origin::Engine("deepl".to_owned()), "engine:deepl"),
            (Origin::Import("OmegaT".to_owned()), "import:OmegaT"),
            (Origin::Engine("a:b".to_owned()), "engine:a:b"),
        ];
        for (origin, written) in origins {
            assert_eq!(origin.to_string(), written);
            assert_eq!(written.parse::<Origin>(), Ok(origin));
        }
        for wrong in ["robot", "robot:x"] {
            assert_eq!(
                wrong.parse::<Origin>(),
                Err(format!(
                    "`{wrong}` is no origin; write `human`, `human:<id>`, `engine:<id>` or `import:<tool>`"
                ))
            );
        }
    }

    #[test]
    fn people_come_before_other_tools_and_engines() {
        let human = Origin::Human(None).rank();
        let import = Origin::Import("x".to_owned()).rank();
        let engine = Origin::Engine("x".to_owned()).rank();
        assert!(human < import && import < engine);
    }

    #[test]
    fn provenance_by_an_origin_knows_nothing_else() {
        let provenance = Provenance::by(Origin::Human(None));
        assert_eq!(provenance.key, None);
        assert_eq!(provenance.note, None);
        assert_eq!(provenance.state, None);
    }
}
