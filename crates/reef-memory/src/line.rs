//! One line of a memory file: a unit as one JSON object.
//!
//! ```json
//! {"source":"Hello :name","target":"Hallo :name","key":"welcome","origin":"engine:deepl","state":"machine","at":"2026-12-05T10:00:00Z"}
//! {"source":{"one":"1 file","other":":count files"},"target":{"one":"1 plik","few":":count pliki","many":":count plików","other":":count pliku"},"origin":"human","at":"2026-12-05T10:00:00Z"}
//! ```
//!
//! The fields are always in this order, and one that is not known is left out:
//! `source`, `target`, `syntax` (when not `plain`), `key`, `note`, `origin`,
//! `state` and `at`. A message with one text is that text, and one with
//! variants is an object of its texts by their conditions (see [`crate::when`]),
//! in the catalog's order. The line is written here rather than by serde, so
//! that the order is the same in every version.

use std::fmt::{self, Write};
use std::marker::PhantomData;

use reef_model::{Key, Message, State, Syntax, Variant};
use serde::Deserialize;
use serde::de::{self, MapAccess, Visitor};

use crate::error::Mistake;
use crate::unit::{Origin, Unit};
use crate::when;

/// `unit` as one line, without its line break.
pub(crate) fn write(unit: &Unit) -> String {
    let mut line = String::from("{");
    let mut field = |name: &str, value: &str| {
        if line.len() > 1 {
            line.push(',');
        }
        quote(&mut line, name);
        line.push(':');
        line.push_str(value);
    };
    let quoted = |text: &str| {
        let mut quoted = String::new();
        quote(&mut quoted, text);
        quoted
    };
    field("source", &texts(&unit.source));
    field("target", &texts(&unit.target));
    match unit.source.syntax {
        Syntax::Plain => {}
        Syntax::Icu => field("syntax", "\"icu\""),
        Syntax::Mf2 => field("syntax", "\"mf2\""),
    }
    if let Some(key) = &unit.key {
        field("key", &quoted(key.as_str()));
    }
    if let Some(note) = &unit.note {
        field("note", &quoted(note));
    }
    field("origin", &quoted(&unit.origin.to_string()));
    if let Some(state) = &unit.state {
        field("state", &quoted(state.as_str()));
    }
    field("at", &quoted(&unit.at.to_string()));
    line.push('}');
    line
}

/// The texts of `message` as JSON: a text, or an object of texts.
pub(crate) fn texts(message: &Message) -> String {
    let mut json = String::new();
    match message.variants.as_slice() {
        [only] if only.when.is_empty() => quote(&mut json, &only.text),
        variants => {
            json.push('{');
            for (index, variant) in variants.iter().enumerate() {
                if index > 0 {
                    json.push(',');
                }
                quote(&mut json, &when::write(&variant.when));
                json.push(':');
                quote(&mut json, &variant.text);
            }
            json.push('}');
        }
    }
    json
}

/// Adds `text` to `json` as a JSON string.
fn quote(json: &mut String, text: &str) {
    json.push('"');
    for character in text.chars() {
        match character {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            '\r' => json.push_str("\\r"),
            '\t' => json.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(json, "\\u{:04x}", u32::from(control));
            }
            other => json.push(other),
        }
    }
    json.push('"');
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    source: Texts,
    target: Texts,
    #[serde(default)]
    syntax: Option<Syntax>,
    key: Option<String>,
    note: Option<String>,
    origin: String,
    state: Option<State>,
    at: String,
}

/// The unit `text`, the line `number` of a file, holds.
pub(crate) fn read(text: &str, number: usize) -> Result<Unit, Mistake> {
    let wrong = |column: usize, what: String, fix: &str| Mistake {
        line: u32::try_from(number).unwrap_or(u32::MAX),
        column: u32::try_from(column.max(1)).unwrap_or(u32::MAX),
        what,
        fix: fix.to_owned(),
    };
    let line: Line = serde_json::from_str(text).map_err(|error| {
        let message = error.to_string();
        let message = message
            .rfind(" at line ")
            .and_then(|at| message.get(..at))
            .unwrap_or(&message);
        let fix = if message.starts_with("unknown field") {
            "remove it, or read the file with the Reef that wrote it"
        } else if message.starts_with("missing field") {
            "add it"
        } else {
            "write one unit as one JSON object on one line, as Reef does"
        };
        wrong(error.column(), message.to_owned(), fix)
    })?;
    let at = line.at.parse().map_err(|error| {
        let what = format!("`{}` is no time: {error}", line.at);
        wrong(
            1,
            what,
            "write it as RFC 3339 in UTC, as 2026-12-05T10:00:00Z",
        )
    })?;
    let origin = line
        .origin
        .parse::<Origin>()
        .map_err(|why| wrong(1, why, "write who translated it"))?;
    let syntax = line.syntax.unwrap_or(Syntax::Plain);
    Ok(Unit {
        source: Message {
            syntax,
            variants: line.source.0,
        },
        target: Message {
            syntax,
            variants: line.target.0,
        },
        key: line.key.map(Key::new),
        note: line.note,
        origin,
        state: line.state,
        at,
    })
}

/// The texts of a message, as a text or an object of texts.
struct Texts(Vec<Variant>);

impl<'de> Deserialize<'de> for Texts {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(TextsVisitor(PhantomData))
    }
}

struct TextsVisitor(PhantomData<Texts>);

impl<'de> Visitor<'de> for TextsVisitor {
    type Value = Texts;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a text, or an object of texts by their conditions")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Texts, E> {
        Ok(Texts(vec![Variant {
            when: Vec::new(),
            text: text.to_owned(),
        }]))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Texts, A::Error> {
        let mut variants: Vec<Variant> = Vec::new();
        while let Some((conditions, text)) = map.next_entry::<String, String>()? {
            let when = when::read(&conditions).map_err(de::Error::custom)?;
            if variants.iter().any(|variant| variant.when == when) {
                return Err(de::Error::custom(format!("`{conditions}` is here twice")));
            }
            variants.push(Variant { when, text });
        }
        if variants.is_empty() {
            return Err(de::Error::custom("a message has at least one text"));
        }
        Ok(Texts(variants))
    }
}

#[cfg(test)]
mod tests;
