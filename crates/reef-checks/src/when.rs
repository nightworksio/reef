//! The conditions of a message's texts, written as one text each: `one`,
//! `ordinal:few`, `=0`, `2..*` or `device=mac`, with `&` between several, and
//! empty for a text that always applies. `reef-context` writes them so, an
//! engine answers with them, and the checks compare by them.

use lunarlight_messageformat as mf;
use reef_model::When;

/// The conditions of a variant, as one text.
#[must_use]
pub fn written(when: &[When]) -> String {
    let end = |end: &Option<i64>| end.map_or_else(|| "*".to_owned(), |end| end.to_string());
    let parts: Vec<String> = when
        .iter()
        .map(|when| match when {
            When::Plural(category) => category.clone(),
            When::Ordinal(category) => format!("ordinal:{category}"),
            When::Count { from, to } if from.is_some() && from == to => format!("={}", end(from)),
            When::Count { from, to } => format!("{}..{}", end(from), end(to)),
            When::Is { what, value } => format!("{what}={value}"),
        })
        .collect();
    parts.join("&")
}

/// A condition, written as one text, as the conditions of a variant.
#[must_use]
pub fn conditions(when: &str) -> Vec<When> {
    let parts = when.split('&').filter(|part| !part.is_empty());
    parts
        .map(|part| match (form(part), part.split_once('=')) {
            (Some(Form::Plural), _) => When::Plural(part.to_owned()),
            (Some(Form::Ordinal), _) => {
                When::Ordinal(part.trim_start_matches("ordinal:").to_owned())
            }
            (None, Some(("", count))) => {
                let count = count.parse().ok();
                When::Count {
                    from: count,
                    to: count,
                }
            }
            (None, Some((what, value))) => When::Is {
                what: what.to_owned(),
                value: value.to_owned(),
            },
            (None, None) => {
                let (from, to) = part.split_once("..").unwrap_or((part, part));
                When::Count {
                    from: from.parse().ok(),
                    to: to.parse().ok(),
                }
            }
        })
        .collect()
}

/// Which kind of category a part of a condition is, if it is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// A plural category: `few`.
    Plural,
    /// An ordinal category: `ordinal:few`.
    Ordinal,
}

pub(crate) fn form(part: &str) -> Option<Form> {
    let category = |name: &str| mf::Category::named(name).is_some();
    if category(part) {
        Some(Form::Plural)
    } else {
        part.strip_prefix("ordinal:")
            .filter(|name| category(name))
            .map(|_| Form::Ordinal)
    }
}

/// A condition, as a problem names it.
pub(crate) fn named(when: &str) -> String {
    if when.is_empty() {
        "the message".to_owned()
    } else {
        format!("`{when}`")
    }
}

/// `option` after the condition `before`.
pub(crate) fn joined(before: &str, option: &str) -> String {
    if before.is_empty() {
        option.to_owned()
    } else {
        format!("{before}&{option}")
    }
}

#[cfg(test)]
mod tests;
