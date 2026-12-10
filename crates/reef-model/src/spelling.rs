//! How catalogs spell a language in the names of their files.

use crate::{FormatId, Locale};

impl FormatId {
    /// `locale` as this format names a file after it: `pt-BR` is `pt_BR` in
    /// Laravel and `pt-rBR` in Android.
    ///
    /// A project may spell its own files otherwise, so this is for a file that
    /// is not there yet. [`spelled`] reads every spelling.
    #[must_use]
    pub fn spell(self, locale: &Locale) -> String {
        let text = locale.as_str();
        match self {
            Self::LaravelPhp | Self::LaravelJson | Self::Po | Self::Arb => text.replace('-', "_"),
            Self::Android => match text.split_once('-') {
                None => text.to_owned(),
                Some((language, region)) if region.len() == 2 => format!("{language}-r{region}"),
                Some(_) => format!("b+{}", text.replace('-', "+")),
            },
            _ => text.to_owned(),
        }
    }
}

/// The language a catalog spells `name`: `pt-BR` for `pt_BR`, `pt-rBR` and
/// `b+pt+BR`.
///
/// A language of that name need not exist. `vendor` is read as one.
#[must_use]
pub fn spelled(name: &str) -> Option<Locale> {
    let subtags: Vec<&str> = name
        .strip_prefix("b+")
        .unwrap_or(name)
        .split(['-', '_', '+'])
        .map(|subtag| {
            // Android's `r` tells a region from a language, and the region
            // after it is never in lower case.
            subtag
                .strip_prefix('r')
                .filter(|region| !region.starts_with(|first: char| first.is_ascii_lowercase()))
                .unwrap_or(subtag)
        })
        .collect();
    subtags.join("-").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_spelled_as_its_format_does() {
        let spell = |format: FormatId, locale: &str| {
            let locale: Locale = locale.parse().expect("it is a tag");
            let name = format.spell(&locale);
            assert_eq!(spelled(&name), Some(locale), "{name} is read back");
            name
        };
        assert_eq!(spell(FormatId::LaravelPhp, "pt-BR"), "pt_BR");
        assert_eq!(spell(FormatId::Po, "zh-Hant-TW"), "zh_Hant_TW");
        assert_eq!(spell(FormatId::I18next, "pt-BR"), "pt-BR");
        assert_eq!(spell(FormatId::Android, "ro"), "ro");
        assert_eq!(spell(FormatId::Android, "pt-BR"), "pt-rBR");
        assert_eq!(spell(FormatId::Android, "es-419"), "b+es+419");
        assert_eq!(spell(FormatId::Android, "sr-Latn"), "b+sr+Latn");
    }

    #[test]
    fn a_name_that_is_no_language_is_none() {
        assert_eq!(spelled(""), None);
        assert_eq!(spelled("auth.php"), None);
    }
}
