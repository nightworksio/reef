//! How catalogs spell a language in the names of their files.

use lunarlight_locale::Spelling;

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
        let underscored = || text.replace('-', "_");
        match self {
            Self::Po => Spelling::Posix
                .write(locale)
                .unwrap_or_else(|_| underscored()),
            Self::LaravelPhp | Self::LaravelJson | Self::Arb => underscored(),
            Self::Android => Spelling::Android
                .write(locale)
                .unwrap_or_else(|_| format!("b+{}", text.replace('-', "+"))),
            _ => text.to_owned(),
        }
    }
}

/// The language a catalog spells `name`: `pt-BR` for `pt_BR`, `pt-rBR` and
/// `b+pt+BR`, and `sr-Latn-RS` for gettext's `sr_RS@latin`.
///
/// A language of that name need not exist. `vendor` is read as one.
#[must_use]
pub fn spelled(name: &str) -> Option<Locale> {
    // gettext's modifier names a script, which follows the language, or a
    // variant, which follows the rest.
    if name.contains('@') {
        return Spelling::Posix.read(name).ok();
    }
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
        assert_eq!(spell(FormatId::Po, "sr-Latn"), "sr@latin");
        assert_eq!(spell(FormatId::Po, "sr-Cyrl-RS"), "sr_RS@cyrillic");
        assert_eq!(spell(FormatId::Po, "ca-valencia"), "ca@valencia");
        assert_eq!(spell(FormatId::Po, "ca-ES-valencia"), "ca_ES@valencia");
        assert_eq!(spell(FormatId::Po, "sr-Latn-ekavsk"), "sr_Latn_ekavsk");
        assert_eq!(spell(FormatId::Po, "de-1996-fonipa"), "de_1996_fonipa");
        assert_eq!(
            spell(FormatId::Po, "de-1996-u-co-phonebk"),
            "de_1996_u_co_phonebk"
        );
        assert_eq!(spell(FormatId::Po, "x-klingon"), "x_klingon");
        assert_eq!(spell(FormatId::I18next, "pt-BR"), "pt-BR");
        assert_eq!(spell(FormatId::Android, "ro"), "ro");
        assert_eq!(spell(FormatId::Android, "pt-BR"), "pt-rBR");
        assert_eq!(spell(FormatId::Android, "es-419"), "b+es+419");
        assert_eq!(spell(FormatId::Android, "sr-Latn"), "b+sr+Latn");
        // Android holds one variant, and a file is still named after two.
        assert_eq!(
            spell(FormatId::Android, "de-1996-fonipa"),
            "b+de+1996+fonipa"
        );
    }

    #[test]
    fn a_name_that_is_no_language_is_none() {
        assert_eq!(spelled(""), None);
        assert_eq!(spelled("auth.php"), None);
        assert_eq!(spelled("de_DE@euro"), None);
        assert_eq!(spelled("@latin"), None);
    }

    #[test]
    fn a_gettext_modifier_is_a_script_or_a_variant() {
        let spelled = |name| spelled(name).map(|locale| locale.as_str().to_owned());
        assert_eq!(spelled("sr@latin").as_deref(), Some("sr-Latn"));
        assert_eq!(spelled("sr_RS@latin").as_deref(), Some("sr-Latn-RS"));
        assert_eq!(spelled("uz@cyrillic").as_deref(), Some("uz-Cyrl"));
        assert_eq!(spelled("be@tarask").as_deref(), Some("be-tarask"));
        assert_eq!(spelled("ca_ES@valencia").as_deref(), Some("ca-ES-valencia"));
    }
}
