//! `lunarlight`: the messages a Lunarlight crate says, in TOML.
//!
//! A crate's catalog is the directory `messages/` beside its manifest:
//! `catalog.toml` says what every id starts with, `en.toml` has each message
//! with a note and its arguments, and a file for each other language has the
//! message, its state, and the hash of the English it was made from. So a
//! language's file is read with the other two, which its
//! [`Place`] holds.
//!
//! The English is the crate's own code, whose functions are generated from it,
//! so Reef reads it and does not write it.

use std::collections::BTreeMap;

use lunarlight_catalog::{
    Catalog as Messages, Declared, Entry as English, Holds, Limits, SETTINGS, SOURCE, Translation,
};
use lunarlight_said::Marking;
use lunarlight_toml::{Toml, Value};
use reef_model::{Catalog, Entry, Key, Locale, Message, State, StateMap};

use crate::{Beside, Change, Error, Faulty, File, Format, Order, Place};

mod library;

pub use library::Library;

/// A crate's messages in one language.
pub(crate) struct Lunarlight;

/// The states a file keeps: nobody approved the message, or somebody who
/// reads the language did.
const DRAFT: &str = "draft";
const REVIEWED: &str = "reviewed";
/// What a message is whose English was reworded since, whatever the file
/// says of it. No file says so: its hash is that of other words.
const STALE: &str = "stale";

/// The keys of a message in a language's file.
const MESSAGE: &str = "message";
const STATE: &str = "state";
const MADE_FROM: &str = "source";

/// What a message says it was made from where nobody knows: the hash of no
/// English, so that it is stale.
const UNKNOWN: &str = "0000000000000000";

/// How the states are mapped to the workflow's, unless a catalog says.
///
/// A program shows a reviewed message to its readers, so it is approved. A
/// draft waits for a person.
fn states() -> StateMap {
    StateMap::of(
        &[
            (DRAFT, "machine"),
            (REVIEWED, "approved"),
            (STALE, "outdated"),
        ],
        &[
            ("missing", &[DRAFT]),
            ("outdated", &[STALE]),
            ("machine", &[DRAFT]),
            ("reviewed", &[REVIEWED]),
            ("reviewed-twice", &[REVIEWED]),
            ("approved", &[REVIEWED]),
            ("done", &[REVIEWED]),
        ],
    )
}

impl Format for Lunarlight {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let messages = messages(file)?;
        let entry = |id: &str, text: &str| Entry {
            key: Key::new(messages.whole_id(id)),
            message: Message::new(file.files.syntax, text),
            description: None,
            state: None,
            references: Vec::new(),
        };
        let entries = if is_source(file.place) {
            let english = messages.messages().iter();
            english
                .map(|english| Entry {
                    description: Some(described(english)),
                    ..entry(english.id(), english.message())
                })
                .collect()
        } else {
            let states = states_of(file);
            let english = by_id(&messages);
            let translated = messages.translations().iter();
            translated
                .flat_map(Translation::messages)
                .map(|translated| {
                    let english = english.get(translated.id());
                    let stale = english.is_some_and(|one| one.source() != translated.source());
                    let native = if stale {
                        STALE
                    } else {
                        translated.state().name()
                    };
                    Entry {
                        state: states.read(native).cloned(),
                        ..entry(translated.id(), translated.message())
                    }
                })
                .collect()
        };
        Ok(vec![Catalog {
            path: file.place.path.clone(),
            locale: file.place.locale.clone(),
            namespace: None,
            entries,
        }])
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        String::new()
    }

    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error> {
        if is_source(file.place) {
            return Err(Error::ReadOnly);
        }
        let messages = messages(file)?;
        let write = Write {
            start: format!("{}.", messages.settings().prefix()),
            english: by_id(&messages),
            states: states_of(file),
            order,
        };
        let mut toml = toml(file.text)?;
        for change in changes {
            let (locale, key) = match change {
                Change::Put { locale, entry } => (locale, &entry.key),
                Change::Remove { locale, key } => (locale, key),
            };
            let refused = |why: Why| Error::Refused {
                key: key.clone(),
                why: why.to_string(),
            };
            if *locale != file.place.locale {
                return Err(refused("it belongs in another file".into()));
            }
            match change {
                Change::Put { entry, .. } => write.put(&mut toml, entry).map_err(refused)?,
                Change::Remove { .. } => write.remove(&mut toml, key).map_err(refused)?,
            }
        }
        Ok(toml.text().to_owned())
    }

    fn beside(&self, place: &Place) -> Vec<String> {
        let (directory, own) = named(place);
        [SETTINGS, SOURCE]
            .into_iter()
            .filter(|name| *name != own)
            .map(|name| format!("{directory}{name}"))
            .collect()
    }

    fn states(&self) -> Option<StateMap> {
        Some(states())
    }

    fn faults(&self, file: &File<'_>) -> Result<Vec<Faulty>, Error> {
        let (directory, _) = named(file.place);
        Ok(library::faulty(&messages(file)?, directory))
    }

    fn libraries(&self, file: &File<'_>) -> Result<BTreeMap<Key, Library>, Error> {
        let messages = messages(file)?;
        let english = messages.messages().iter();
        Ok(english
            .map(|one| (Key::new(messages.whole_id(one.id())), Library::of(one)))
            .collect())
    }
}

/// The directory of a file, with the `/` after it, and the file's name in it.
fn named(place: &Place) -> (&str, &str) {
    let name = place.path.rfind('/').map_or(0, |at| at + 1);
    place.path.split_at(name)
}

/// Whether the file is the English, which every other is made from.
fn is_source(place: &Place) -> bool {
    named(place).1 == SOURCE
}

/// How the states of `file` are mapped to the workflow's.
fn states_of(file: &File<'_>) -> StateMap {
    file.files.states.clone().unwrap_or_else(states)
}

/// The crate's catalog, as the files beside `file` have it, and the language
/// `file` is of.
fn messages(file: &File<'_>) -> Result<Messages, Error> {
    let (directory, own) = named(file.place);
    let mut files = vec![(own, file.text)];
    for name in [SETTINGS, SOURCE] {
        if name == own {
            continue;
        }
        let path = format!("{directory}{name}");
        let Some(text) = file.place.held(&path) else {
            let why = "is not there".to_owned();
            return Err(Error::Beside { path, why });
        };
        files.push((name, text));
    }
    Messages::read(files, Limits::new()).map_err(|error| {
        if error.file() != own {
            return Error::Beside {
                path: format!("{directory}{}", error.file()),
                why: format!("cannot be read: {error}"),
            };
        }
        let reason = error.reason();
        Error::Syntax {
            line: error.line().unwrap_or(1),
            what: match error.path() {
                "" => reason.to_string(),
                path => format!("`{path}`: {reason}"),
            },
        }
    })
}

/// The messages in English, by their ids.
fn by_id(messages: &Messages) -> BTreeMap<&str, &English> {
    let english = messages.messages().iter();
    english.map(|english| (english.id(), english)).collect()
}

/// `text`, to change a value at a time.
fn toml(text: &str) -> Result<Toml, Error> {
    let limits = lunarlight_toml::Limits::new().bytes(Limits::new().most_bytes());
    Toml::read(text, limits).map_err(|error| Error::Syntax {
        line: error.line().unwrap_or(1),
        what: error.reason().to_string(),
    })
}

/// What a translator is told of a message: its note, and what each of its
/// arguments is.
fn described(english: &English) -> String {
    let mut told = english.note().to_owned();
    for argument in english.arguments() {
        told.push('\n');
        told.push_str(&argued(argument));
    }
    told
}

/// What an argument is, as a line of a description.
fn argued(argument: &Declared) -> String {
    let holds = match argument.holds() {
        Some(Holds::Name) => ", a name, which is the same in every language",
        Some(Holds::Words) => ", the words of somebody else, after a colon or in quotes",
        _ => "",
    };
    let shown = match argument.marking() {
        Marking::Private => ", kept from some readers",
        Marking::Public => "",
    };
    let (name, kind) = (argument.name(), argument.kind().name());
    format!("{{${name}}}: {kind}{holds}{shown}")
}

/// Why a change is refused, by Reef or by what writes the file.
type Why = Box<dyn std::error::Error>;

/// What every change to one file is made by.
struct Write<'w> {
    /// What each key starts with that is of this catalog.
    start: String,
    english: BTreeMap<&'w str, &'w English>,
    states: StateMap,
    order: Order<'w>,
}

impl Write<'_> {
    /// The id of the message `key`, without what every one of this catalog
    /// starts with. Nothing for one of another.
    fn id<'k>(&self, key: &'k Key) -> Option<&'k str> {
        key.as_str().strip_prefix(&self.start)
    }

    fn remove(&self, toml: &mut Toml, key: &Key) -> Result<(), Why> {
        let path = self.id(key).map(path).unwrap_or_default();
        if text(toml, &path, MESSAGE).is_none() {
            return Ok(());
        }
        Ok(toml.remove(&path)?)
    }

    fn put(&self, toml: &mut Toml, entry: &Entry) -> Result<(), Why> {
        let found = self.id(&entry.key);
        let found = found.and_then(|id| Some((id, self.english.get(id)?)));
        let Some((id, english)) = found else {
            return Err("the catalog has no such message in English".into());
        };
        let [variant] = entry.message.variants.as_slice() else {
            return Err("a message of MessageFormat 2 keeps its variants in its text".into());
        };
        if !variant.when.is_empty() {
            return Err("a message of MessageFormat 2 keeps its variants in its text".into());
        }
        let path = path(id);
        let has = |key: &str| text(toml, &path, key);
        let (message, word, made_from) = (has(MESSAGE), has(STATE), has(MADE_FROM));
        let is_new = message.is_none();
        let changed = message.as_deref() != Some(variant.text.as_str());
        let source = english.source();
        let values = [
            (MESSAGE, variant.text.clone()),
            (
                STATE,
                self.state(
                    entry.state.as_ref(),
                    word,
                    made_from.as_ref() == Some(&source),
                    changed,
                ),
            ),
            (
                MADE_FROM,
                if self.is_made_now(entry.state.as_ref(), changed) {
                    source
                } else {
                    made_from.unwrap_or_else(|| UNKNOWN.to_owned())
                },
            ),
        ];
        let made = if is_new {
            self.add(toml, &entry.key, &path, values)
        } else {
            values.into_iter().try_for_each(|(key, value)| {
                let mut path = path.clone();
                path.push(key);
                toml.set(&path, &Value::Text(value))
            })
        };
        Ok(made?)
    }

    /// The word a file is to say of a message in `state`, where it says `word`
    /// now, of a text that is `fresh`: made from the English as it is.
    ///
    /// A text that `changed` and that nobody gave a state is a draft, as
    /// whoever approved the one before it did not see it.
    fn state(
        &self,
        state: Option<&State>,
        word: Option<String>,
        fresh: bool,
        changed: bool,
    ) -> String {
        let now = word.as_deref().map(|word| if fresh { word } else { STALE });
        let is_kept = |native: &str| [DRAFT, REVIEWED].contains(&native);
        let given = state.and_then(|state| self.states.write(state, now, is_kept));
        match (given, word) {
            (Some(given), _) => given.to_owned(),
            (None, Some(word)) if state.is_some() || !changed => word,
            _ => DRAFT.to_owned(),
        }
    }

    /// Whether a message put in `state` is one made from the English as it is
    /// now. One that is outdated is not, and of one that nothing is said of
    /// and whose text is as it was, nobody knows more than before.
    fn is_made_now(&self, state: Option<&State>, changed: bool) -> bool {
        state.map_or(changed, |state| Some(state) != self.states.read(STALE))
    }

    /// Adds the message `key` at `path`: after the one it comes after in the
    /// English, or else where the file's other messages of its group end.
    fn add(
        &self,
        toml: &mut Toml,
        key: &Key,
        path: &[&str],
        values: [(&str, String); 3],
    ) -> Result<(), lunarlight_toml::Error> {
        let values = values.into_iter();
        let values = values.map(|(key, value)| (key.to_owned(), Value::Text(value)));
        let message = Value::Table(values.collect());
        let after = self
            .order
            .beside(key, |other| after(toml, &self::path(self.id(other)?)));
        let Some(Beside::After(at)) = after else {
            return toml.put(path, &message);
        };
        let limits = lunarlight_toml::Limits::new().bytes(Limits::new().most_bytes());
        let (before, rest) = toml.text().split_at(at);
        // Written into a file of one empty line, whose end its lines take, with
        // an empty line before it: the first stands for the line before.
        let end = if before.ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut section = Toml::read(end, limits)?;
        section.put(path, &message)?;
        let section = section.text();
        let section = section.strip_prefix(end).unwrap_or(section);
        *toml = Toml::read(&format!("{before}{section}{rest}"), limits)?;
        Ok(())
    }
}

/// The key path of the message `id`: a table for each part of it.
fn path(id: &str) -> Vec<&str> {
    id.split('.').collect()
}

/// The text at `key` of the message at `path`.
fn text(toml: &Toml, path: &[&str], key: &str) -> Option<String> {
    let mut path = path.to_vec();
    path.push(key);
    match toml.get(&path) {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    }
}

/// Where the lines of the message at `path` end, and another's may start.
/// Nothing where the file has it not, or not as a section of its own.
fn after(toml: &Toml, path: &[&str]) -> Option<usize> {
    if toml.sectioned(path) != Some(true) {
        return None;
    }
    let ends = [MESSAGE, STATE, MADE_FROM].into_iter().map(|key| {
        let mut path = path.to_vec();
        path.push(key);
        toml.span(&path).map(|span| span.end)
    });
    let last = ends.max().flatten()?;
    let rest = toml.text().get(last..)?;
    Some(last + rest.find('\n')? + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_no_toml_is_refused_at_its_line() {
        let error = toml("[a]\n[b").expect_err("it is refused").to_string();
        assert!(error.starts_with("line 2: "), "{error}");
    }
}
