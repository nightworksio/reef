//! Which plurals a format's library chooses between.

use reef_model::{FormatId, Locale, Syntax};

use crate::laravel;

/// The plural categories a plain message of `format` chooses between in
/// `locale`, where the library that shows it counts them by rules of its own
/// and not by CLDR's: Laravel gives Polish three forms, where CLDR names
/// four. Nothing where CLDR's are the ones, or where a message's syntax has
/// its own plurals.
#[must_use]
pub fn categories(
    format: FormatId,
    syntax: Syntax,
    locale: &Locale,
) -> Option<&'static [&'static str]> {
    match (syntax, format) {
        (Syntax::Plain, FormatId::LaravelPhp | FormatId::LaravelJson) => {
            Some(laravel::categories(locale))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
