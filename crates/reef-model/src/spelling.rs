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
            Self::Po => gettext(locale).unwrap_or_else(|| text.replace('-', "_")),
            Self::LaravelPhp | Self::LaravelJson | Self::Arb => text.replace('-', "_"),
            Self::Android => match text.split_once('-') {
                None => text.to_owned(),
                Some((language, region)) if region.len() == 2 => format!("{language}-r{region}"),
                Some(_) => format!("b+{}", text.replace('-', "+")),
            },
            _ => text.to_owned(),
        }
    }
}

/// The scripts gettext names in a locale's `@modifier`, as in `sr@latin`.
const SCRIPTS: [(&str, &str); 4] = [
    ("Latn", "latin"),
    ("Cyrl", "cyrillic"),
    ("Deva", "devanagari"),
    ("Arab", "arabic"),
];

/// `locale` as gettext names it, where that differs from its subtags with
/// `_` between them: a script or a variant is an `@modifier` after the region,
/// as in `sr_RS@latin` and `ca@valencia`.
fn gettext(locale: &Locale) -> Option<String> {
    let language = locale.language()?;
    let region = locale.region().map(|region| format!("_{region}"));
    let mut variants = locale.variants();
    let modifier = match (locale.script(), variants.next()) {
        (Some(script), None) => SCRIPTS.iter().find(|(tag, _)| *tag == script)?.1,
        (None, Some(variant)) => variant,
        _ => return None,
    };
    let plain = variants.next().is_none() && locale.extensions().is_none();
    plain.then(|| format!("{language}{}@{modifier}", region.unwrap_or_default()))
}

/// The language a catalog spells `name`: `pt-BR` for `pt_BR`, `pt-rBR` and
/// `b+pt+BR`, and `sr-Latn-RS` for gettext's `sr_RS@latin`.
///
/// A language of that name need not exist. `vendor` is read as one.
#[must_use]
pub fn spelled(name: &str) -> Option<Locale> {
    let (name, modifier) = name
        .split_once('@')
        .map_or((name, None), |(name, modifier)| (name, Some(modifier)));
    let mut subtags: Vec<&str> = name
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
    // gettext's modifier names a script, which follows the language, or a
    // variant, which follows the rest.
    match modifier.map(|modifier| SCRIPTS.iter().find(|(_, name)| *name == modifier)) {
        Some(Some((script, _))) => subtags.insert(1.min(subtags.len()), script),
        Some(None) => subtags.extend(modifier),
        None => {}
    }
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
