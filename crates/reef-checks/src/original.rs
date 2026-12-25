//! A message, as a translation of it is held to it.

use lunarlight_messageformat as mf;
use lunarlight_messageformat::placeholder::Style;
use reef_formats::Limit;
use reef_memory::SlotKind;
use reef_model::{FormatId, Locale, Message, Syntax, When};
use serde::{Deserialize, Serialize};

use crate::when::{Form, form, joined, written};

/// One text of a translation, and when it is the one shown.
///
/// `when` is written as [`written`](crate::written) writes the conditions of
/// a message's texts: `one`, `ordinal:few`, `=0`, `2..*` or `device=mac`,
/// with `&` between several, and empty for a text that always applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// When it is shown.
    pub when: String,
    /// The text.
    pub text: String,
}

impl Said {
    /// `text`, shown `when`.
    #[must_use]
    pub fn new(when: &str, text: &str) -> Self {
        Self {
            when: when.to_owned(),
            text: text.to_owned(),
        }
    }
}

/// A message in the source language, with what a translation of it into one
/// language is held to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Original {
    /// The language translated into.
    pub into: Locale,
    /// How its texts are written.
    pub syntax: Syntax,
    /// How it writes its placeholders, where its format says.
    pub writes: Option<Style>,
    /// Its texts, in the catalog's order.
    pub texts: Vec<Said>,
    /// The placeholders of its texts, each once, as written: those a scan
    /// finds and those its format writes. A translation has no other.
    pub values: Vec<String>,
    /// The plural categories of `into`, where the message has plurals.
    pub plurals: Vec<&'static str>,
    /// The ordinal categories of `into`, where the message has ordinals.
    pub ordinals: Vec<&'static str>,
    /// How long a translation may be, where its place says.
    pub limit: Option<Limit>,
}

impl Original {
    /// `message`, of a catalog of `format`, as a translation into `into` is
    /// held to it, no longer than `limit`.
    #[must_use]
    pub fn of(message: &Message, format: FormatId, into: &Locale, limit: Option<Limit>) -> Self {
        let syntax = message.syntax;
        let writes = reef_formats::placeholders::style(format, syntax);
        let mut values: Vec<String> = Vec::new();
        for variant in &message.variants {
            let kept = reef_memory::kept(&variant.text, syntax, writes).into_iter();
            for slot in kept.filter(|slot| slot.kind == SlotKind::Placeholder) {
                let value = variant.text.get(slot.range).unwrap_or_default();
                if !values.iter().any(|known| known == value) {
                    values.push(value.to_owned());
                }
            }
        }
        let has = |of: fn(&When) -> bool| {
            let mut whens = message.variants.iter().flat_map(|variant| &variant.when);
            whens.any(of)
        };
        let categories = |rules: mf::PluralRules| rules.categories().map(|(c, _)| c.name());
        // The plurals the format's library counts, where it counts its own.
        let counted = reef_formats::plurals::categories(format, syntax, into);
        let plurals = if has(|when| matches!(when, When::Plural(_))) {
            counted.map_or_else(
                || categories(mf::PluralRules::cardinal(into)).collect(),
                <[&str]>::to_vec,
            )
        } else {
            Vec::new()
        };
        let ordinals = if has(|when| matches!(when, When::Ordinal(_))) {
            categories(mf::PluralRules::ordinal(into)).collect()
        } else {
            Vec::new()
        };
        let texts = message.variants.iter();
        Self {
            into: into.clone(),
            syntax,
            writes,
            texts: texts
                .map(|variant| Said::new(&written(&variant.when), &variant.text))
                .collect(),
            values,
            plurals,
            ordinals,
            limit,
        }
    }

    /// The conditions a translation needs a text for: the message's, with
    /// each plural or ordinal category for those of the language translated
    /// into.
    #[must_use]
    pub fn expected(&self) -> Vec<String> {
        let mut wanted: Vec<String> = Vec::new();
        for text in &self.texts {
            let mut combined = vec![String::new()];
            for part in text.when.split('&').filter(|part| !part.is_empty()) {
                let options: Vec<String> = match form(part) {
                    Some(Form::Plural) => self.plurals.iter().map(|&c| c.to_owned()).collect(),
                    Some(Form::Ordinal) => self
                        .ordinals
                        .iter()
                        .map(|c| format!("ordinal:{c}"))
                        .collect(),
                    None => vec![part.to_owned()],
                };
                combined = combined
                    .iter()
                    .flat_map(|before| options.iter().map(move |option| joined(before, option)))
                    .collect();
            }
            for when in combined {
                if !wanted.contains(&when) {
                    wanted.push(when);
                }
            }
        }
        wanted
    }

    /// The text a translation's text for `when` is held to: the one for the
    /// same condition, or else the one for `other`, or else the first.
    pub(crate) fn source_of(&self, when: &str) -> &str {
        let other: Vec<&str> = when
            .split('&')
            .map(|part| match form(part) {
                Some(Form::Plural) => "other",
                Some(Form::Ordinal) => "ordinal:other",
                None => part,
            })
            .collect();
        let other = other.join("&");
        let texts = &self.texts;
        let found = texts.iter().find(|text| text.when == when);
        let found = found.or_else(|| texts.iter().find(|text| text.when == other));
        found
            .or(texts.first())
            .map_or("", |text| text.text.as_str())
    }
}

#[cfg(test)]
mod tests;
