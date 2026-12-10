//! What tells that a source message has changed.

use std::fmt::{self, Write};

use sha2::{Digest, Sha256};

use crate::{Entry, When};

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
        let mut hash = Sha256::new();
        // Each text goes in after its length, so that no two messages are the
        // same bytes.
        let mut add = |text: &str| {
            hash.update((text.len() as u64).to_le_bytes());
            hash.update(text);
        };
        add(entry.description.as_deref().unwrap_or_default());
        for variant in &entry.message.variants {
            for when in &variant.when {
                let (kind, first, second) = parts(when);
                add(kind);
                add(&first);
                add(&second);
            }
            add("text");
            add(&variant.text);
        }
        let digest = hash.finalize();
        let hex = digest.iter().take(16).fold(String::new(), |mut hex, byte| {
            // Writing to a `String` cannot fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        });
        Self(hex)
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

/// A condition as three texts.
fn parts(when: &When) -> (&'static str, String, String) {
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
    use crate::{Key, Message, Syntax, Variant};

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
    fn a_fingerprint_stays_the_same_between_versions() {
        assert_eq!(
            Fingerprint::of(&entry("Hello")).to_string(),
            "87f093923b17e8e746d700bd09ec1f68"
        );
    }
}
