//! What tells that a source message has changed.

use std::fmt;
use std::str::FromStr;

use lunarlight_crypto::{Framing, Parts};

use crate::{Entry, Message, When};

/// A hash of a source message and of what its catalog says about it. When it
/// moves, the message's translations are outdated.
///
/// Fingerprints are kept beside the catalogs and compared by later versions of
/// Reef, so what is hashed never changes. They are kept for every translation,
/// so a fingerprint is half a SHA-256, which is enough to tell texts apart.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fingerprint(String);

impl Fingerprint {
    /// The fingerprint of the source language's `entry`.
    ///
    /// Its key and its syntax are not in it: a renamed key, or a setting in
    /// `reef.toml`, leaves every translation as good as it was.
    #[must_use]
    pub fn of(entry: &Entry) -> Self {
        Self::hashed(
            entry.description.as_deref().unwrap_or_default(),
            &entry.message,
        )
    }

    /// The fingerprint of a translation's `message`, its text alone: what a
    /// record keeps, so that a text changed in its catalog outside Reef is
    /// told from the one Reef wrote. It is that of an entry without a
    /// description.
    #[must_use]
    pub fn of_message(message: &Message) -> Self {
        Self::hashed("", message)
    }

    /// The hash of `description` and `message`.
    fn hashed(description: &str, message: &Message) -> Self {
        // Each text goes in after its length, so that no two messages are the
        // same bytes. No tag goes before them: what is kept has none.
        let mut parts = Parts::untagged(Framing::LittleEndian);
        parts.push(description);
        for variant in &message.variants {
            for when in &variant.when {
                let (kind, first, second) = condition(when);
                parts.push(kind).push(first).push(second);
            }
            parts.push("text").push(&variant.text);
        }
        Self(parts.digest().half_hex())
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

/// A fingerprint as it was written down, beside a catalog or in a store.
impl FromStr for Fingerprint {
    type Err = NotFingerprint;

    fn from_str(text: &str) -> Result<Self, NotFingerprint> {
        let digits = |text: &str| {
            text.bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        };
        if text.len() == 32 && digits(text) {
            Ok(Self(text.to_owned()))
        } else {
            Err(NotFingerprint)
        }
    }
}

/// A text that is no fingerprint: one is 32 digits of lowercase hexadecimal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotFingerprint;

impl fmt::Display for NotFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a fingerprint is 32 digits of lowercase hexadecimal")
    }
}

impl std::error::Error for NotFingerprint {}

/// A condition as three texts.
fn condition(when: &When) -> (&'static str, String, String) {
    let end = |end: &Option<i64>| end.map_or_else(|| "*".to_owned(), |end| end.to_string());
    match when {
        When::Plural(category) => ("plural", category.clone(), String::new()),
        When::Ordinal(category) => ("ordinal", category.clone(), String::new()),
        When::Count { from, to } => ("count", end(from), end(to)),
        When::Is { what, value } => ("is", what.clone(), value.clone()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{Key, Syntax, Variant};

    fn entry(text: &str) -> Entry {
        Entry {
            key: Key::new("a"),
            message: Message::new(Syntax::Plain, text),
            description: None,
            state: None,
            references: Vec::new(),
        }
    }

    fn when(when: When) -> Entry {
        let mut entry = entry("Hello");
        entry.message.variants = vec![Variant {
            when: vec![when],
            text: "Hello".to_owned(),
        }];
        entry
    }

    #[test]
    fn a_message_alone_is_the_entry_without_its_description() {
        let described = Entry {
            description: Some("a greeting".to_owned()),
            ..entry("Hello")
        };
        let alone = Fingerprint::of_message(&described.message);
        assert_eq!(alone, Fingerprint::of(&entry("Hello")));
        assert_ne!(alone, Fingerprint::of(&described));
    }

    #[test]
    fn every_part_of_a_message_moves_its_fingerprint() {
        let described = Entry {
            description: Some("a greeting".to_owned()),
            ..entry("Hello")
        };
        let entries = [
            entry("Hello"),
            entry("Hello."),
            described,
            when(When::Plural("one".to_owned())),
            when(When::Ordinal("one".to_owned())),
            when(When::Plural("other".to_owned())),
            when(When::Count {
                from: Some(2),
                to: None,
            }),
            when(When::Count {
                from: None,
                to: Some(2),
            }),
            when(When::Is {
                what: "context".to_owned(),
                value: "male".to_owned(),
            }),
        ];
        let fingerprints: BTreeSet<String> = entries
            .iter()
            .map(|entry| Fingerprint::of(entry).to_string())
            .collect();
        assert_eq!(fingerprints.len(), entries.len());
    }

    #[test]
    fn a_renamed_key_another_syntax_and_references_leave_it_where_it_was() {
        let mut other = entry("Hello");
        other.key = Key::new("b");
        other.message.syntax = Syntax::Icu;
        other.references = vec!["src/main.c:12".to_owned()];
        assert_eq!(Fingerprint::of(&other), Fingerprint::of(&entry("Hello")));
    }

    #[test]
    fn a_fingerprint_is_read_back_as_it_was_written() {
        let written = Fingerprint::of(&entry("Hello"));
        assert_eq!(written.to_string().parse(), Ok(written));
        for text in [
            "",
            "87f0",
            "87F093923B17E8E746D700BD09EC1F68",
            "87f093923b17e8e746d700bd09ec1f6g",
        ] {
            assert_eq!(text.parse::<Fingerprint>(), Err(NotFingerprint));
        }
        assert_eq!(
            NotFingerprint.to_string(),
            "a fingerprint is 32 digits of lowercase hexadecimal"
        );
    }

    #[test]
    fn a_fingerprint_stays_the_same_between_versions() {
        assert_eq!(
            Fingerprint::of(&entry("Hello")).to_string(),
            "87f093923b17e8e746d700bd09ec1f68"
        );
    }
}
