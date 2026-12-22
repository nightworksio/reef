//! What of a message's text a translation keeps as it is written.
//!
//! A text is read twice. The format of its catalog says how it writes a
//! placeholder, and `lunarlight-messageformat` reads one as the program that
//! shows the message does: `$t(terms)` in i18next, `%#@files@` in a
//! `.stringsdict`, `%1$,d` on Android. Beside that it is scanned, as
//! `reef-memory` scans every text, for tags and for what any format writes: a
//! project may have set its library to other delimiters than its format's own.

use std::cmp::Reverse;
use std::ops::Range;

use lunarlight_messageformat::placeholder::{Placeholder, Style};
use reef_memory::{Abstracted, SlotKind};
use reef_model::{FormatId, Syntax};

use crate::payload::PlaceholderKind;

/// How a plain message of `format` writes its placeholders. Nothing where
/// that is not the format's to say: a PO or an XLIFF file holds the messages
/// of any program, and a document those of any template.
pub(crate) const fn style(format: FormatId, syntax: Syntax) -> Option<Style> {
    match (syntax, format) {
        (Syntax::Plain, FormatId::LaravelPhp | FormatId::LaravelJson) => Some(Style::Laravel),
        (Syntax::Plain, FormatId::I18next) => Some(Style::I18next),
        (Syntax::Plain, FormatId::VueI18n) => Some(Style::VueI18n),
        (Syntax::Plain, FormatId::Android) => Some(Style::AndroidText),
        (Syntax::Plain, FormatId::Xcstrings | FormatId::Strings | FormatId::Stringsdict) => {
            Some(Style::Apple)
        }
        _ => None,
    }
}

/// The bytes of `text` a translation keeps, in order, and what each is: its
/// placeholders and its tags. None overlaps another: a placeholder within
/// another is kept with it.
#[must_use]
pub fn kept(
    text: &str,
    syntax: Syntax,
    style: Option<Style>,
) -> Vec<(Range<usize>, PlaceholderKind)> {
    let read = style.and_then(|style| style.find(text).ok());
    let mut found: Vec<(Range<usize>, PlaceholderKind)> = read
        .into_iter()
        .flatten()
        .map(|Placeholder { span, .. }| (span, PlaceholderKind::Value))
        .collect();
    for slot in Abstracted::of(text, syntax).slots() {
        let kind = match slot.kind {
            SlotKind::Number => continue,
            SlotKind::Placeholder => PlaceholderKind::Value,
            SlotKind::Open | SlotKind::Close | SlotKind::Standalone => PlaceholderKind::Tag,
        };
        found.push((slot.range.clone(), kind));
    }
    found.sort_by_key(|(range, _)| (range.start, Reverse(range.end)));
    let mut kept: Vec<(Range<usize>, PlaceholderKind)> = Vec::new();
    for (range, kind) in found {
        match kept.last_mut() {
            Some((last, _)) if range.start < last.end => last.end = last.end.max(range.end),
            _ => kept.push((range, kind)),
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(text: &str, style: Option<Style>) -> Vec<&str> {
        let kept = kept(text, Syntax::Plain, style).into_iter();
        kept.map(|(range, _)| &text[range]).collect()
    }

    #[test]
    fn a_placeholder_is_read_as_its_format_writes_it() {
        for (style, text, expected) in [
            (
                Style::I18next,
                "See $t(terms, { \"n\": {{n}} }) for {{count}}",
                vec!["$t(terms, { \"n\": {{n}} })", "{{count}}"],
            ),
            (Style::Apple, "%#@files@ left", vec!["%#@files@"]),
            (Style::AndroidText, "Total %1$,d", vec!["%1$,d"]),
            // The text is the message as the app has it: a `\` is itself.
            (Style::AndroidText, r"C:\users %1$,d", vec!["%1$,d"]),
            (Style::VueI18n, "%{name} pays", vec!["%{name}"]),
        ] {
            assert_eq!(written(text, Some(style)), expected, "{text}");
        }
    }

    #[test]
    fn what_the_format_does_not_write_is_scanned_for() {
        // i18next, set to one brace on each side.
        assert_eq!(
            written("Pay <b>{amount}</b>", Some(Style::I18next)),
            ["<b>", "{amount}", "</b>"]
        );
        // One that does not read at all is scanned whole.
        assert_eq!(
            written("{{count}} of {{", Some(Style::I18next)),
            ["{{count}}"]
        );
        assert_eq!(written("Hi :name, 3 new", None), [":name"]);
    }

    #[test]
    fn two_that_overlap_are_kept_as_one() {
        // The brace is read up to its `}`, and the key of the link past it.
        assert_eq!(written("{@:a} b", Some(Style::Laravel)), ["{@:a}"]);
        assert_eq!(
            written("<a href=\":url\">", Some(Style::Laravel)),
            ["<a href=\":url\">"]
        );
    }

    #[test]
    fn only_a_format_that_has_one_way_to_write_a_placeholder_says_it() {
        for (format, expected) in [
            (FormatId::LaravelPhp, Some(Style::Laravel)),
            (FormatId::LaravelJson, Some(Style::Laravel)),
            (FormatId::I18next, Some(Style::I18next)),
            (FormatId::VueI18n, Some(Style::VueI18n)),
            (FormatId::Android, Some(Style::AndroidText)),
            (FormatId::Xcstrings, Some(Style::Apple)),
            (FormatId::Strings, Some(Style::Apple)),
            (FormatId::Stringsdict, Some(Style::Apple)),
            (FormatId::Po, None),
            (FormatId::Xliff, None),
            (FormatId::Markdown, None),
        ] {
            assert_eq!(style(format, Syntax::Plain), expected, "{format:?}");
            assert_eq!(style(format, Syntax::Icu), None, "{format:?}");
        }
    }
}
