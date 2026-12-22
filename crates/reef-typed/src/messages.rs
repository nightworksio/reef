//! The keys of the source catalogs, and what each message is given.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use lunarlight_messageformat::placeholder::PlaceholderKind;
use lunarlight_messageformat::{ArgumentKind, Message as Parsed, Syntax as Parser};
use reef_model::{Catalog, FormatId, Key, Syntax, Variant, When};

/// The messages of the source catalogs, each once, in the order of their keys.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Messages {
    /// Each message.
    pub list: Vec<Typed>,
    /// The keys whose text does not read in its syntax, whose arguments are
    /// therefore not known.
    pub unread: Vec<Key>,
}

/// A message of the source language, as its key's type says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    /// Its key, as code writes it.
    pub key: Key,
    /// The format of the catalog it is in.
    pub format: FormatId,
    /// How its texts are written.
    pub syntax: Syntax,
    /// Its texts, as the catalog keeps them apart.
    pub variants: Vec<Variant>,
    /// What it is given, by name: `None` where that is not known, because its
    /// format does not say how a placeholder is written or its text does not
    /// read.
    pub arguments: Option<BTreeMap<String, Kind>>,
    /// Whether the catalog chooses its text by a count, as Laravel's `|` and
    /// i18next's `_one` and `_other` do.
    pub counted: bool,
}

/// What an argument is taken as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A text.
    Text,
    /// A number: a count that chooses a plural, or one formatted as a number.
    Number,
    /// A moment, formatted as a date or a time.
    Date,
    /// Whatever is written as it is: a text or a number.
    Any,
}

impl Kind {
    /// What an argument written as both `self` and `other` is: the one that
    /// says more where the other is written as it is, and anything where the
    /// two disagree.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (one, two) if one == two => one,
            (Self::Any, said) | (said, Self::Any) => said,
            _ => Self::Any,
        }
    }

    /// What a placeholder converts its value as: `d` and `f` take a number,
    /// `s` a text and Java's `t` a moment, as do i18next's formats of those
    /// names. Any other is written as it is.
    fn converted(conversion: Option<&str>) -> Self {
        let first = conversion.and_then(|conversion| conversion.split(',').next());
        match first {
            Some("s" | "ls") => Self::Text,
            Some("t" | "datetime") => Self::Date,
            Some("number" | "currency" | "relativetime") => Self::Number,
            Some(size) if size.len() <= 3 && size.ends_with(['d', 'u', 'f']) => Self::Number,
            _ => Self::Any,
        }
    }

    /// What a message of ICU or MF2 takes an argument for.
    fn taken(kinds: impl IntoIterator<Item = ArgumentKind>) -> Self {
        kinds
            .into_iter()
            .map(|kind| match kind {
                ArgumentKind::Number => Self::Number,
                ArgumentKind::DateTime => Self::Date,
                _ => Self::Text,
            })
            .reduce(Self::and)
            .unwrap_or(Self::Any)
    }
}

impl Messages {
    /// The messages of `catalogs`, each with the format it is in. A key in
    /// more than one is the first one's.
    #[must_use]
    pub fn of<'c>(catalogs: impl IntoIterator<Item = (FormatId, &'c Catalog)>) -> Self {
        let mut found: BTreeMap<&Key, Typed> = BTreeMap::new();
        let mut unread = Vec::new();
        for (format, catalog) in catalogs {
            for entry in &catalog.entries {
                if found.contains_key(&entry.key) {
                    continue;
                }
                let message = &entry.message;
                let counted = message.variants.iter().any(|variant| {
                    variant.when.iter().any(|when| {
                        matches!(
                            when,
                            When::Plural(_) | When::Ordinal(_) | When::Count { .. }
                        )
                    })
                });
                let arguments = match arguments(format, message.syntax, &message.variants) {
                    Ok(Some(mut arguments)) => {
                        if counted {
                            let count = arguments.entry("count".to_owned()).or_insert(Kind::Any);
                            *count = count.and(Kind::Number);
                        }
                        Some(arguments)
                    }
                    Ok(None) => None,
                    Err(()) => {
                        unread.push(entry.key.clone());
                        None
                    }
                };
                found.insert(
                    &entry.key,
                    Typed {
                        key: entry.key.clone(),
                        format,
                        syntax: message.syntax,
                        variants: message.variants.clone(),
                        arguments,
                        counted,
                    },
                );
            }
        }
        unread.sort();
        Self {
            list: found.into_values().collect(),
            unread,
        }
    }
}

impl Typed {
    /// What the message says, for its doc comment: its text, or each of its
    /// texts after what chooses it.
    #[must_use]
    pub fn doc(&self) -> String {
        if let [variant] = self.variants.as_slice()
            && variant.when.is_empty()
        {
            return variant.text.clone();
        }
        let mut doc = String::new();
        for variant in &self.variants {
            let when: Vec<String> = variant.when.iter().map(chosen).collect();
            let when = if when.is_empty() {
                "otherwise".to_owned()
            } else {
                when.join(", ")
            };
            // Writing to a `String` cannot fail.
            let _ = writeln!(doc, "{when}: {}", variant.text);
        }
        doc
    }
}

/// What chooses a variant, as a reader of the doc knows it.
fn chosen(when: &When) -> String {
    let end = |end: Option<i64>| end.map_or_else(|| "*".to_owned(), |end| end.to_string());
    match when {
        When::Plural(category) => category.clone(),
        When::Ordinal(category) => format!("ordinal {category}"),
        When::Count { from, to } if from == to => format!("{{{}}}", end(*from)),
        When::Count { from, to } => format!("[{},{}]", end(*from), end(*to)),
        When::Is { what, value } => format!("{what} {value}"),
    }
}

/// What the variants of a message of `format` are given, by name. `None`
/// where the format does not say how a plain message writes a placeholder.
///
/// # Errors
///
/// Where a text does not read in its syntax.
fn arguments(
    format: FormatId,
    syntax: Syntax,
    variants: &[Variant],
) -> Result<Option<BTreeMap<String, Kind>>, ()> {
    let mut found: BTreeMap<String, Kind> = BTreeMap::new();
    let mut add = |name: String, kind: Kind| {
        let had = found.entry(name).or_insert(kind);
        *had = had.and(kind);
    };
    let parser = match syntax {
        Syntax::Plain => None,
        Syntax::Icu => Some(Parser::One),
        Syntax::Mf2 => Some(Parser::Two),
    };
    if let Some(parser) = parser {
        for variant in variants {
            let parsed = Parsed::parse(&variant.text, parser).map_err(|_| ())?;
            for argument in parsed.arguments() {
                add(argument.name, Kind::taken(argument.kinds));
            }
        }
        return Ok(Some(found));
    }
    let Some(style) = reef_formats::placeholders(format, syntax) else {
        return Ok(None);
    };
    for variant in variants {
        for placeholder in style.find(&variant.text).map_err(|_| ())? {
            let name = match placeholder.kind {
                PlaceholderKind::Named(name) => name,
                PlaceholderKind::Positional(at) | PlaceholderKind::Next(at) => at.to_string(),
                _ => continue,
            };
            add(name, Kind::converted(placeholder.conversion.as_deref()));
        }
    }
    Ok(Some(found))
}
