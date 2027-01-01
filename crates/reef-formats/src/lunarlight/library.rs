//! What `lunarlight-catalog` finds wrong with a crate's messages, beside what
//! Reef's own checks find.
//!
//! It refuses a whole catalog for one fault, so a crate does not start with a
//! message that has one. What is found of the English is found of its files. A
//! translation is found fault with by itself, before any file has it: an
//! engine's answer, or what somebody types.

use lunarlight_catalog::{
    Catalog, Entry, Finding, FindingKind, Holds, Limits, SETTINGS, SOURCE, check,
};
use lunarlight_said::Marking;
use lunarlight_toml::{Toml, Value};
use reef_model::{Key, Locale};

use super::{DRAFT, MADE_FROM, MESSAGE, STATE, Why};
use crate::{Fault, FaultKind, Faulty};

/// What the library that shows a message holds a translation of it to, beside
/// what the checks hold every message of its syntax to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library(Entry);

/// The id of the one message of a catalog that is made to have it checked.
const ONE: &str = "one";

impl Library {
    /// Of the message `english`.
    pub(super) fn of(english: &Entry) -> Self {
        Self(english.clone())
    }

    /// What is wrong with `text` as its translation into `into`.
    #[must_use]
    pub fn faults(&self, into: &Locale, text: &str) -> Vec<Fault> {
        self.found(into, text).unwrap_or_else(|why| {
            let what = format!("the library that shows it cannot read it: {why}");
            let kind = FaultKind::Message;
            vec![Fault { kind, what }]
        })
    }

    /// The library checks a catalog and no text, so a catalog is made of the
    /// one message.
    fn found(&self, into: &Locale, text: &str) -> Result<Vec<Fault>, Why> {
        let file = format!("{}.toml", into.canonical());
        let english = self.english()?;
        let translation = one(vec![
            (MESSAGE, worded(text)),
            (STATE, worded(DRAFT)),
            (MADE_FROM, worded(&self.0.source())),
        ])?;
        let files = [
            (SETTINGS, "prefix = \"reef\""),
            (SOURCE, &english),
            (&file, &translation),
        ];
        let found = check(&Catalog::read(files, Limits::new())?);
        let own = found.iter().filter(|one| one.file() == file);
        // Of a translation the checks say this themselves, by what is unsound.
        let own = own.filter(|one| one.kind() != FindingKind::Unsound);
        Ok(own.filter_map(fault).collect())
    }

    /// The English file of the one message.
    fn english(&self) -> Result<String, Why> {
        let arguments = self.0.arguments().iter().map(|argument| {
            let shown = match argument.marking() {
                Marking::Public => "public",
                Marking::Private => "private",
            };
            let holds = match argument.holds() {
                Some(Holds::Name) => Some("name"),
                Some(Holds::Words) => Some("words"),
                _ => None,
            };
            let mut declared = vec![
                ("kind", worded(argument.kind().name())),
                ("shown", worded(shown)),
            ];
            declared.extend(holds.map(|holds| ("holds", worded(holds))));
            (argument.name(), table(declared))
        });
        one(vec![
            ("note", worded(self.0.note())),
            (MESSAGE, worded(self.0.message())),
            ("arguments", table(arguments.collect())),
        ])
    }
}

/// What is wrong with the settings and the English of `messages`, whose files
/// are in `directory`.
pub(super) fn faulty(messages: &Catalog, directory: &str) -> Vec<Faulty> {
    let found = check(messages);
    let own = found
        .iter()
        .filter(|one| [SETTINGS, SOURCE].contains(&one.file()));
    own.filter_map(|one| {
        Some(Faulty {
            path: format!("{directory}{}", one.file()),
            key: Key::new(one.id()),
            fault: fault(one)?,
        })
    })
    .collect()
}

/// What `found` is as a fault, unless a check of Reef says it.
fn fault(found: &Finding) -> Option<Fault> {
    let kind = match found.kind() {
        FindingKind::BadMessage
        | FindingKind::OtherArguments
        | FindingKind::UnknownId
        | FindingKind::Stale
        | FindingKind::Missing
        | FindingKind::Draft => return None,
        FindingKind::UndeclaredArgument
        | FindingKind::UnusedArgument
        | FindingKind::MisusedArgument
        | FindingKind::UnsaidText
        | FindingKind::BareWords
        | FindingKind::PrivateInSentence => FaultKind::Argument,
        _ => FaultKind::Message,
    };
    let what = found.what().to_owned();
    Some(Fault { kind, what })
}

/// The file of one message, which has `values`.
fn one(values: Vec<(&str, Value)>) -> Result<String, Why> {
    let limits = lunarlight_toml::Limits::new().bytes(Limits::new().most_bytes());
    let mut toml = Toml::read("", limits)?;
    toml.put(&[ONE], &table(values))?;
    Ok(toml.text().to_owned())
}

fn table(values: Vec<(&str, Value)>) -> Value {
    let values = values.into_iter();
    Value::Table(values.map(|(key, value)| (key.to_owned(), value)).collect())
}

fn worded(text: &str) -> Value {
    Value::Text(text.to_owned())
}
