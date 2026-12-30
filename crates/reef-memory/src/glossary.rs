//! The glossary: the terms of a project, and how each is translated.
//!
//! It is `.reef/glossary.toml` unless `[glossary] file` in `reef.toml` says
//! otherwise:
//!
//! ```toml
//! case = "insensitive"        # the preset; a term may say otherwise
//!
//! [[term]]
//! source = "Beatrax"
//! keep = true                 # not translated, in any language
//! note = "The product."
//!
//! [[term]]
//! source = "invoice"
//! note = "What a customer pays."
//! locale.nl = "factuur"
//! locale.de = { use = "Rechnung", forbid = ["Faktura"], note = "Formal." }
//! ```
//!
//! A term is found in a text as a whole word or phrase, in any case unless it
//! is `sensitive`. A locale's `use` is the translation a text in it must have,
//! also for a term that is kept elsewhere, and `forbid` the ones it must not.
//! A term that is kept is in a translation where a word starts with it: a
//! language that declines its names gives it an ending, as Finnish writes
//! `Reefiin` for "into Reef".

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::ops::Range;

use reef_model::{Errors, Locale, Mistake};
use serde::de::value::MapAccessDeserializer;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use toml::Spanned;

use crate::find::{Case, find, starts};

/// A project's terms.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Glossary {
    /// Its terms, in the file's order.
    pub terms: Vec<Term>,
}

/// One term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    /// The term, as the source language writes it.
    pub source: String,
    /// Whether it is found only as written.
    pub case: Case,
    /// Whether it stays as it is in every language that has no `use` for it.
    pub keep: bool,
    /// What it means, for a translator.
    pub note: Option<String>,
    /// How each language translates it.
    pub locales: BTreeMap<Locale, Translation>,
}

/// How one language translates a term.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Translation {
    /// The translation a text must have.
    pub required: Option<String>,
    /// Translations a text must not have.
    pub forbidden: Vec<String>,
    /// What a translator into this language should know.
    pub note: Option<String>,
}

/// A term, found in a source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit<'g> {
    /// The term.
    pub term: &'g Term,
    /// Where it is in the text.
    pub range: Range<usize>,
    /// How the language asked for translates it, where the glossary says.
    pub translation: Option<&'g Translation>,
}

impl Hit<'_> {
    /// What the translation must have for it: the language's `use`, or the
    /// term itself when it is kept.
    #[must_use]
    pub fn required(&self) -> Option<&str> {
        let required = self
            .translation
            .and_then(|translation| translation.required.as_deref());
        required.or_else(|| self.term.keep.then_some(self.term.source.as_str()))
    }
}

/// A forbidden translation, found in a translated text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forbidden<'g> {
    /// The term it is a translation of.
    pub term: &'g Term,
    /// The forbidden translation.
    pub word: &'g str,
    /// Where it is in the text.
    pub range: Range<usize>,
}

impl Glossary {
    /// The glossary the file named `file`, `text`, holds.
    ///
    /// # Errors
    ///
    /// Every mistake, with its line and the fix. A mistake in how the file is
    /// written hides the ones in what it says, so it comes alone.
    pub fn read(file: &str, text: &str) -> Result<Self, Errors> {
        let written: File = toml::from_str(text).map_err(|error| {
            let at = error.span().map_or(0, |span| span.start);
            let what = error.message().trim_end().to_owned();
            Errors::new(
                file,
                vec![Mistake::at(
                    text,
                    at,
                    what,
                    "write it as the glossary's example does",
                )],
            )
        })?;
        let mut mistakes = Vec::new();
        let mut terms: Vec<Term> = Vec::new();
        for term in written.term {
            let span = term.source.span();
            let source = term.source.into_inner();
            let case = term.case.unwrap_or(written.case);
            let mut wrong =
                |what: String, fix: &str| mistakes.push(Mistake::at(text, span.start, what, fix));
            if source.trim().is_empty() {
                wrong(
                    "a term has no text".to_owned(),
                    "write the term in `source`",
                );
            }
            let same = |known: &Term| {
                let whole = 0..known.source.len();
                matches!(find(&known.source, &source, case).as_slice(), [only] if *only == whole)
            };
            if terms.iter().any(same) {
                wrong(format!("`{source}` is here twice"), "keep one of them");
            }
            let mut locales = BTreeMap::new();
            if let Some(written) = term.locale {
                let at = written.span().start;
                for (tag, translation) in written.into_inner() {
                    match language(&tag) {
                        Ok(locale) => {
                            locales.insert(locale, translation.0);
                        }
                        Err((what, fix)) => mistakes.push(Mistake::at(text, at, what, fix)),
                    }
                }
            }
            terms.push(Term {
                source,
                case,
                keep: term.keep,
                note: term.note,
                locales,
            });
        }
        if mistakes.is_empty() {
            Ok(Self { terms })
        } else {
            Err(Errors::new(file, mistakes))
        }
    }

    /// The terms in the source `text`, in its order, with how `locale`
    /// translates each. Where two overlap, the longer is the one found.
    #[must_use]
    pub fn hits(&self, text: &str, locale: &Locale) -> Vec<Hit<'_>> {
        let mut hits: Vec<Hit<'_>> = self
            .terms
            .iter()
            .flat_map(|term| {
                find(text, &term.source, term.case)
                    .into_iter()
                    .map(move |range| Hit {
                        term,
                        range,
                        translation: term.locales.get(locale),
                    })
            })
            .collect();
        hits.sort_by_key(|hit| (hit.range.start, Reverse(hit.range.end)));
        let mut end = 0;
        hits.retain(|hit| {
            let apart = hit.range.start >= end;
            if apart {
                end = hit.range.end;
            }
            apart
        });
        hits
    }

    /// The terms of the source `text` whose translation into `locale`,
    /// `translation`, does not have what the glossary requires of it: the
    /// language's `use`, or the term itself where it is kept. A `use` is found
    /// as its term is, as a whole word or phrase, in its case; a term that is
    /// kept is there where a word starts with it, in its case, as a language
    /// may give it an ending.
    #[must_use]
    pub fn lacking(&self, text: &str, translation: &str, locale: &Locale) -> Vec<Hit<'_>> {
        let mut hits = self.hits(text, locale);
        hits.retain(|hit| {
            let case = hit.term.case;
            let used = hit.translation.and_then(|of| of.required.as_deref());
            match used {
                Some(used) => find(translation, used, case).is_empty(),
                None => hit.term.keep && !starts(translation, &hit.term.source, case),
            }
        });
        hits
    }

    /// The forbidden translations in `text`, a translation into `locale`, in
    /// its order.
    #[must_use]
    pub fn forbidden(&self, text: &str, locale: &Locale) -> Vec<Forbidden<'_>> {
        let mut found: Vec<Forbidden<'_>> = Vec::new();
        for term in &self.terms {
            let words = term
                .locales
                .get(locale)
                .map(|translation| &translation.forbidden);
            for word in words.into_iter().flatten() {
                let ranges = find(text, word, term.case).into_iter();
                found.extend(ranges.map(|range| Forbidden { term, word, range }));
            }
        }
        found.sort_by_key(|forbidden| forbidden.range.start);
        found
    }
}

/// The language `tag` names, or what is wrong with it and the fix.
pub(crate) fn language(tag: &str) -> Result<Locale, (String, String)> {
    let parse = |text: &str| {
        text.parse::<Locale>()
            .and_then(|locale| locale.validate().map(|()| locale))
    };
    parse(tag).map_err(|error| {
        let fix = parse(&tag.replace('_', "-")).map_or_else(
            |_| "write a BCP 47 tag, such as `nl` or `pt-BR`".to_owned(),
            |meant| format!("write `{meant}`"),
        );
        (format!("`{tag}` is no language: {error}"), fix)
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    case: Case,
    #[serde(default)]
    term: Vec<WrittenTerm>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenTerm {
    source: Spanned<String>,
    case: Option<Case>,
    #[serde(default)]
    keep: bool,
    note: Option<String>,
    locale: Option<Spanned<BTreeMap<String, Written>>>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct WrittenTranslation {
    #[serde(rename = "use")]
    required: Option<String>,
    #[serde(default)]
    forbid: Vec<String>,
    note: Option<String>,
}

/// A translation, written as the text to use or as a table.
struct Written(Translation);

impl<'de> Deserialize<'de> for Written {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(WrittenVisitor(PhantomData))
    }
}

struct WrittenVisitor(PhantomData<Written>);

impl<'de> Visitor<'de> for WrittenVisitor {
    type Value = Written;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the translation to use, or a table with `use`, `forbid` and `note`")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Written, E> {
        Ok(Written(Translation {
            required: Some(text.to_owned()),
            ..Translation::default()
        }))
    }

    fn visit_map<A: MapAccess<'de>>(self, table: A) -> Result<Written, A::Error> {
        let written = WrittenTranslation::deserialize(MapAccessDeserializer::new(table))?;
        Ok(Written(Translation {
            required: written.required,
            forbidden: written.forbid,
            note: written.note,
        }))
    }
}

#[cfg(test)]
mod tests;
