//! A message, as a translation of it is held to it.

use lunarlight_messageformat as mf;
use lunarlight_messageformat::placeholder::Style;
use reef_formats::{Library, Limit};
use reef_memory::SlotKind;
use reef_model::{FormatId, Locale, Message, Syntax, When};
use serde::{Deserialize, Serialize};

use crate::when::{Form, conditions, form, joined, written};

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
    /// The names of the values the app passes into its texts, where every one
    /// is known, and none where it is not. Laravel replaces a name wherever it
    /// stands, so with `n` passed `:nmin` is `:n` and the text `min`.
    pub passed: Vec<String>,
    /// Whether a helper of the app takes its key and may pass values that are
    /// not known, so that a name may end before its letters do.
    pub handed: bool,
    /// The plural categories of `into`, where the message has plurals.
    pub plurals: Vec<&'static str>,
    /// The ordinal categories of `into`, where the message has ordinals.
    pub ordinals: Vec<&'static str>,
    /// Whether one text without conditions may stand for every count: the
    /// language has one form for all, and what shows the message takes it.
    pub one_for_all: bool,
    /// How long a translation may be, where its place says.
    pub limit: Option<Limit>,
    /// What the library that shows it holds a translation to, where its format
    /// has one that asks for more than its syntax does.
    pub library: Option<Library>,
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
        let forms: Vec<&str> = counted.map_or_else(
            || categories(mf::PluralRules::cardinal(into)).collect(),
            <[&str]>::to_vec,
        );
        let one_form = forms.len() == 1;
        let plurals = if has(|when| matches!(when, When::Plural(_))) {
            forms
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
            passed: Vec::new(),
            handed: false,
            plurals,
            ordinals,
            // Android and gettext keep plurals apart from other texts, and
            // the app asks for one of them.
            one_for_all: one_form
                && syntax == Syntax::Plain
                && matches!(
                    format,
                    FormatId::LaravelPhp
                        | FormatId::LaravelJson
                        | FormatId::I18next
                        | FormatId::VueI18n
                ),
            limit,
            library: None,
        }
    }

    /// Whether one text without conditions is a whole translation of it: it
    /// is told apart by counts alone, and one may stand for all.
    pub(crate) fn takes_one_for_all(&self) -> bool {
        let by_count = |said: &Said| {
            let all = conditions(&said.when);
            !all.is_empty()
                && all
                    .iter()
                    .all(|when| matches!(when, When::Plural(_) | When::Count { .. }))
        };
        self.one_for_all && self.texts.iter().all(by_count)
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
    #[must_use]
    pub fn source_of(&self, when: &str) -> &str {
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
