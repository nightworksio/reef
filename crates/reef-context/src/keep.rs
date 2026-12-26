//! What of a message's text a translation keeps as it is written.
//!
//! `reef-formats` says how a format writes its placeholders, and
//! `reef-memory` reads a text for what of it is kept, as the checks of
//! `reef-checks` read it too. Here each is named as the payload names it.

use std::ops::Range;

use lunarlight_messageformat::placeholder::Style;
use reef_memory::SlotKind;
use reef_model::Syntax;

use crate::payload::PlaceholderKind;

pub(crate) use reef_formats::placeholders::style;

/// The bytes of `text` a translation keeps, in order, and what each is: its
/// placeholders and its tags. None overlaps another: a placeholder within
/// another is kept with it.
#[must_use]
pub fn kept(
    text: &str,
    syntax: Syntax,
    style: Option<Style>,
) -> Vec<(Range<usize>, PlaceholderKind)> {
    let kept = reef_memory::kept(text, syntax, style).into_iter();
    kept.map(|slot| {
        let kind = if slot.kind == SlotKind::Placeholder {
            PlaceholderKind::Value
        } else {
            PlaceholderKind::Tag
        };
        (slot.range, kind)
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placeholder_is_a_value_and_a_tag_is_a_tag() {
        let text = "Pay <b>:amount</b><br/>";
        let kinds: Vec<(&str, PlaceholderKind)> = kept(text, Syntax::Plain, Some(Style::Laravel))
            .into_iter()
            .map(|(range, kind)| (&text[range], kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("<b>", PlaceholderKind::Tag),
                (":amount", PlaceholderKind::Value),
                ("</b>", PlaceholderKind::Tag),
                ("<br/>", PlaceholderKind::Tag)
            ]
        );
    }
}
