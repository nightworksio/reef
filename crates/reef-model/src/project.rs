//! A project, and where its catalogs are.

use serde::{Deserialize, Serialize};

use crate::{Locale, Syntax};

/// One app, as `reef.toml` describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The language its texts are written in first.
    pub source: Locale,
    /// The languages it is translated into, without the source.
    pub locales: Vec<Locale>,
    /// Where its catalogs are.
    pub catalogs: Vec<CatalogFiles>,
    /// The directories its code is in.
    pub roots: Vec<String>,
}

/// The files of one `[[catalog]]`: a text in every language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogFiles {
    /// Their format.
    pub format: FormatId,
    /// Where they are, from the project's root. `{locale}` stands for the
    /// language as the format spells it, `*` for any part of a name and `**`
    /// for any directories.
    pub path: String,
    /// Where the source language is, when `path` does not lead there: Android
    /// keeps it in `values`, without a language.
    pub source: Option<String>,
    /// How their messages are written.
    pub syntax: Syntax,
}

/// The formats Reef reads and writes, by the name `reef.toml` gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FormatId {
    /// Laravel's PHP arrays.
    LaravelPhp,
    /// Laravel's JSON, keyed by the source text.
    LaravelJson,
    /// i18next JSON.
    I18next,
    /// vue-i18n JSON.
    VueI18n,
    /// JSON with ICU messages.
    IcuJson,
    /// gettext PO.
    Po,
    /// XLIFF 1.2 and 2.
    Xliff,
    /// Android's `strings.xml`.
    Android,
    /// Apple's String Catalogs.
    Xcstrings,
    /// Flutter's ARB.
    Arb,
    /// Markdown and MDX.
    Markdown,
    /// fastlane's store listings.
    Fastlane,
}

impl FormatId {
    /// Its name in `reef.toml`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::LaravelPhp => "laravel-php",
            Self::LaravelJson => "laravel-json",
            Self::I18next => "i18next",
            Self::VueI18n => "vue-i18n",
            Self::IcuJson => "icu-json",
            Self::Po => "po",
            Self::Xliff => "xliff",
            Self::Android => "android",
            Self::Xcstrings => "xcstrings",
            Self::Arb => "arb",
            Self::Markdown => "markdown",
            Self::Fastlane => "fastlane",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_format_is_named_as_reef_toml_names_it() {
        use serde::de::IntoDeserializer;
        use serde::de::value::{Error, StrDeserializer};

        use FormatId::{
            Android, Arb, Fastlane, I18next, IcuJson, LaravelJson, LaravelPhp, Markdown, Po,
            VueI18n, Xcstrings, Xliff,
        };
        let all = [
            LaravelPhp,
            LaravelJson,
            I18next,
            VueI18n,
            IcuJson,
            Po,
            Xliff,
            Android,
            Xcstrings,
            Arb,
            Markdown,
            Fastlane,
        ];
        for format in all {
            let name: StrDeserializer<'_, Error> = format.name().into_deserializer();
            assert_eq!(FormatId::deserialize(name), Ok(format));
        }
    }
}
