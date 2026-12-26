//! How a format writes the placeholders of its plain messages.

use lunarlight_messageformat::placeholder::Style;
use reef_model::{FormatId, Syntax};

/// How a plain message of `format` writes its placeholders, as the library
/// that shows it reads them. Nothing where that is not the format's to say:
/// a PO or an XLIFF file holds the messages of any program, a document those
/// of any template, and an ICU or `MessageFormat` 2 message has a syntax of
/// its own.
#[must_use]
pub const fn style(format: FormatId, syntax: Syntax) -> Option<Style> {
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
mod tests;
