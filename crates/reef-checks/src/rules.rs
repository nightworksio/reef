//! What the glossary and the style guide ask of a translation, text by text.
//!
//! - `glossary`: a term of the source is translated as the language's `use`
//!   says, a term that is kept is kept, and no translation the language
//!   forbids is written.
//! - `formality`: the reader is addressed as the language's style guide
//!   says, by the words the guide names for each way. A language without a
//!   guide is not held to any.
//! - `length`: a text is no more than `max_ratio` times as long as its
//!   source, the guide's or else `[checks]`'s, where the source has at least
//!   `min_source` characters. A character is what a reader sees as one, so
//!   an emoji of several code points is.

use lunarlight_unicode::grapheme;
use reef_config::{Check, Checks, Severity};
use reef_memory::{Formality, Glossary, StyleGuide};
use reef_model::Locale;

use crate::original::{Original, Said};
use crate::problem::Problem;

/// What a project's translators are told besides the message: its glossary,
/// and the style guide of the language translated into.
#[derive(Debug, Clone, Copy, Default)]
pub struct Guides<'a> {
    /// The glossary, where the project has one.
    pub glossary: Option<&'a Glossary>,
    /// The style guide of the language, where the project has one.
    pub style: Option<&'a StyleGuide>,
}

/// What is wrong with `texts`, a translation of `original`, by what `guides`
/// ask of it, as serious as `checks` makes each for its language. A text for
/// a condition the message has no text for is held to the one it is held to
/// by [`validate`](crate::validate).
#[must_use]
pub fn guided(
    original: &Original,
    texts: &[Said],
    guides: Guides<'_>,
    checks: &Checks,
) -> Vec<Problem> {
    let into = &original.into;
    let mut problems = Vec::new();
    let mut add = |check: Check, when: &str, what: String| {
        let severity = checks.severity(check, into);
        if severity != Severity::Off {
            problems.push(Problem {
                check,
                severity,
                when: when.to_owned(),
                what,
            });
        }
    };
    for said in texts {
        let (when, text) = (said.when.as_str(), said.text.as_str());
        let source = original.source_of(when);
        if let Some(glossary) = guides.glossary {
            for what in glossary_of(glossary, source, text, into) {
                add(Check::Glossary, when, what);
            }
        }
        if let Some(style) = guides.style {
            for what in formality_of(style, text) {
                add(Check::Formality, when, what);
            }
        }
        let ratio = guides.style.and_then(|style| style.max_ratio);
        let ratio = ratio.unwrap_or(checks.max_ratio);
        if let Some(what) = too_long_for(source, text, ratio, checks.min_source) {
            add(Check::Length, when, what);
        }
    }
    problems
}

/// What the glossary finds wrong with `text`, a translation of `source` into
/// `into`.
fn glossary_of(glossary: &Glossary, source: &str, text: &str, into: &Locale) -> Vec<String> {
    let mut found = Vec::new();
    for hit in glossary.lacking(source, text, into) {
        let term = &hit.term.source;
        let what = match hit.translation.and_then(|t| t.required.as_deref()) {
            Some(required) => format!("`{term}` is translated as `{required}`, which is not here"),
            None => format!("`{term}` is kept as it is, and is not here"),
        };
        found.push(what);
    }
    for forbidden in glossary.forbidden(text, into) {
        let (word, term) = (forbidden.word, &forbidden.term.source);
        found.push(format!("`{word}` is not written for `{term}`"));
    }
    found
}

/// The words of `text` that address the reader otherwise than `style` asks.
fn formality_of(style: &StyleGuide, text: &str) -> Vec<String> {
    // A word addresses the reader one way, and is named only where the
    // guide asks for the other.
    let way = |formality: Formality| {
        if formality == Formality::Formal {
            "formally"
        } else {
            "informally"
        }
    };
    style
        .mismatches(text)
        .iter()
        .map(|address| {
            format!(
                "`{}` addresses the reader {}, and the style guide asks for it {}",
                text.get(address.range.clone()).unwrap_or(address.word),
                way(address.formality),
                way(style.formality),
            )
        })
        .collect()
}

/// What is wrong with `text` for being more than `ratio` times as long as
/// `source`, where `source` has at least `least` characters.
fn too_long_for(source: &str, text: &str, ratio: f64, least: usize) -> Option<String> {
    let (from, to) = (grapheme::count(source), grapheme::count(text));
    // A count of characters is well within what an `f64` holds exactly.
    let most = f64::from(u32::try_from(from).unwrap_or(u32::MAX)) * ratio;
    let length = f64::from(u32::try_from(to).unwrap_or(u32::MAX));
    (from >= least && length > most).then(|| {
        format!("the text has {to} characters, more than {ratio} times the {from} of its source")
    })
}

#[cfg(test)]
mod tests;
