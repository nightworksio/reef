//! How the messages of a format write their placeholders.

use lunarlight_messageformat::placeholder::Style;
use reef_model::{FormatId, Syntax};

/// How a plain message of `format` writes its placeholders. Nothing where
/// that is not the format's to say: a PO or an XLIFF file holds the messages
/// of any program, and a document those of any template. An ICU or an MF2
/// message is read as one.
#[must_use]
pub const fn placeholders(format: FormatId, syntax: Syntax) -> Option<Style> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(placeholders(format, Syntax::Plain), expected, "{format:?}");
            assert_eq!(placeholders(format, Syntax::Icu), None, "{format:?}");
        }
    }
}
