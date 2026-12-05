//! Style guides: per locale, how a translation should read.
//!
//! A guide is `.reef/style/<locale>.md`: free text for translators and
//! engines, after settings in TOML between two lines of `+++`, all of which
//! may be left out:
//!
//! ```markdown
//! +++
//! formality = "informal"      # formal | informal | any (the preset)
//! tone = "friendly and short"
//! max_ratio = 1.3             # how many times as long as its source a text may be
//!
//! [markers]                   # replaces the preset of the language
//! formal = ["u", "uw"]
//! informal = ["je", "jij", "jouw"]
//!
//! [[rule]]
//! avoid = "Klik hier"
//! prefer = "a link that says where it leads"
//! note = "Screen readers list links by their text."
//! +++
//!
//! We write the way we speak to a friend …
//! ```
//!
//! A locale without a guide has the preset: any formality, and the words that
//! mark each for its language.

mod markers;

use std::ops::Range;

use reef_model::Locale;
use serde::Deserialize;
use toml::Spanned;

use crate::error::{Errors, Mistake};
use crate::find::{Case, find};

/// How a translation into one locale should read.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleGuide {
    /// How the reader is addressed.
    pub formality: Formality,
    /// The words that address the reader, each way.
    pub markers: Markers,
    /// The tone, in words.
    pub tone: Option<String>,
    /// How many times as long as its source a translation may be, where the
    /// guide says rather than `[checks] length`.
    pub max_ratio: Option<f64>,
    /// What to write and what not.
    pub rules: Vec<Rule>,
    /// The free text, for translators and engines.
    pub guidance: String,
}

/// How the reader is addressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Formality {
    /// Either way. The preset.
    #[default]
    Any,
    /// Formally: `u`, `Sie`, `vous`.
    Formal,
    /// Informally: `je`, `du`, `tu`.
    Informal,
}

/// The words that address the reader, each way.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Markers {
    /// Formally.
    pub formal: Vec<String>,
    /// Informally.
    pub informal: Vec<String>,
}

/// Something to write, or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// What a translation should not have.
    pub avoid: String,
    /// What to write instead.
    pub prefer: Option<String>,
    /// Why.
    pub note: Option<String>,
}

/// A word in a text that addresses the reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address<'s> {
    /// Which way: [`Formality::Formal`] or [`Formality::Informal`].
    pub formality: Formality,
    /// The marker found.
    pub word: &'s str,
    /// Where it is in the text.
    pub range: Range<usize>,
}

impl StyleGuide {
    /// The guide of a locale that has no file.
    #[must_use]
    pub fn preset(locale: &Locale) -> Self {
        let (formal, informal) = markers::preset(locale.language().unwrap_or_default());
        let owned = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
        Self {
            formality: Formality::Any,
            markers: Markers {
                formal: owned(formal),
                informal: owned(informal),
            },
            tone: None,
            max_ratio: None,
            rules: Vec::new(),
            guidance: String::new(),
        }
    }

    /// The guide for `locale` the file named `file`, `text`, holds.
    ///
    /// # Errors
    ///
    /// Every mistake in its settings, with its line and the fix.
    pub fn read(locale: &Locale, file: &str, text: &str) -> Result<Self, Errors> {
        let mut guide = Self::preset(locale);
        let fail = |at: usize, what: String, fix: &str| {
            Errors::new(file, vec![Mistake::at(text, at, what, fix)])
        };
        let Some(after) = text
            .strip_prefix("+++\n")
            .or_else(|| text.strip_prefix("+++\r\n"))
        else {
            text.clone_into(&mut guide.guidance);
            return Ok(guide);
        };
        let start = text.len() - after.len();
        let mut offset = 0;
        let mut close = None;
        for line in after.split_inclusive('\n') {
            if line.trim_end_matches(['\r', '\n']) == "+++" {
                close = Some((offset, offset + line.len()));
                break;
            }
            offset += line.len();
        }
        let (close, past) = close.ok_or_else(|| {
            fail(
                0,
                "the settings are not closed".to_owned(),
                "end them with a line of `+++`",
            )
        })?;
        let settings = after.get(..close).unwrap_or_default();
        let body = after.get(past..).unwrap_or_default();
        let written: Settings = toml::from_str(settings).map_err(|error| {
            let at = start + error.span().map_or(0, |span| span.start);
            fail(
                at,
                error.message().trim_end().to_owned(),
                "write it as the style guide's example does",
            )
        })?;
        if let Some(ratio) = written.max_ratio {
            let at = start + ratio.span().start;
            let ratio = *ratio.get_ref();
            if !(ratio.is_finite() && ratio > 0.0) {
                return Err(fail(
                    at,
                    format!("`max_ratio` is {ratio}"),
                    "write a number above 0, such as 1.4",
                ));
            }
            guide.max_ratio = Some(ratio);
        }
        for rule in &written.rule {
            if rule.avoid.get_ref().trim().is_empty() {
                let at = start + rule.avoid.span().start;
                return Err(fail(
                    at,
                    "a rule avoids nothing".to_owned(),
                    "write what to avoid in `avoid`",
                ));
            }
        }
        guide.formality = written.formality;
        guide.tone = written.tone;
        if let Some(markers) = written.markers {
            guide.markers.formal = markers.formal.unwrap_or(guide.markers.formal);
            guide.markers.informal = markers.informal.unwrap_or(guide.markers.informal);
        }
        guide.rules = written
            .rule
            .into_iter()
            .map(|rule| Rule {
                avoid: rule.avoid.into_inner(),
                prefer: rule.prefer,
                note: rule.note,
            })
            .collect();
        body.clone_into(&mut guide.guidance);
        Ok(guide)
    }

    /// Every word in `text` that addresses the reader, in its order.
    #[must_use]
    pub fn address<'s>(&'s self, text: &str) -> Vec<Address<'s>> {
        let ways = [
            (Formality::Formal, &self.markers.formal),
            (Formality::Informal, &self.markers.informal),
        ];
        let mut found: Vec<Address<'s>> = Vec::new();
        for (formality, words) in ways {
            for word in words {
                let case = if word.chars().next().is_some_and(char::is_uppercase) {
                    Case::Sensitive
                } else {
                    Case::Insensitive
                };
                found.extend(find(text, word, case).into_iter().map(|range| Address {
                    formality,
                    word,
                    range,
                }));
            }
        }
        found.sort_by_key(|address| address.range.start);
        found
    }

    /// The words in `text` that address the reader otherwise than the guide
    /// says. None when it allows either way.
    #[must_use]
    pub fn mismatches<'s>(&'s self, text: &str) -> Vec<Address<'s>> {
        let mut found = self.address(text);
        found.retain(|address| {
            self.formality != Formality::Any && address.formality != self.formality
        });
        found
    }

    /// Each rule whose `avoid` is in `text`, with where, in the text's order.
    #[must_use]
    pub fn avoided<'s>(&'s self, text: &str) -> Vec<(&'s Rule, Range<usize>)> {
        let mut found: Vec<(&Rule, Range<usize>)> = self
            .rules
            .iter()
            .flat_map(|rule| {
                find(text, &rule.avoid, Case::Insensitive)
                    .into_iter()
                    .map(move |range| (rule, range))
            })
            .collect();
        found.sort_by_key(|(_, range)| range.start);
        found
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[serde(default)]
    formality: Formality,
    tone: Option<String>,
    max_ratio: Option<Spanned<f64>>,
    markers: Option<WrittenMarkers>,
    #[serde(default)]
    rule: Vec<WrittenRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenMarkers {
    formal: Option<Vec<String>>,
    informal: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenRule {
    avoid: Spanned<String>,
    prefer: Option<String>,
    note: Option<String>,
}

#[cfg(test)]
mod tests;
