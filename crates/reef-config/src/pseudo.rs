//! `[pseudo]`: the test language `reef pseudo` writes, with its presets.

use reef_model::{FormatId, Locale};
use serde::Deserialize;

use crate::file::Language;

/// The test language: the source's own texts, written so that the running app
/// shows which are cut off, put together from pieces or never went through a
/// catalog. It is no translation, and `locales` may not name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pseudo {
    /// Its tag: the source's language in the region `XA`, unless `reef.toml`
    /// says.
    pub locale: Locale,
    /// How its texts are written.
    pub writes: lunarlight_messageformat::Pseudo,
    /// The catalogs it is written for, by their format.
    pub formats: Vec<FormatId>,
}

impl Pseudo {
    /// Whether `locale` is the test language, however it is spelled.
    #[must_use]
    pub fn is(&self, locale: &Locale) -> bool {
        self.locale.canonical() == locale.canonical()
    }
}

/// The region of a test language. ISO 3166 leaves `XA` to its users for ever,
/// so nobody lives there, and Android and CLDR name their own `en-XA` by it.
pub(crate) const REGION: &str = "XA";

/// The formats it is written in: every one that Reef writes and an app shows,
/// a file of its own for each language.
pub(crate) const FORMATS: [FormatId; 11] = [
    FormatId::LaravelPhp,
    FormatId::LaravelJson,
    FormatId::I18next,
    FormatId::VueI18n,
    FormatId::IcuJson,
    FormatId::Po,
    FormatId::Xliff,
    FormatId::Android,
    FormatId::Arb,
    FormatId::Markdown,
    FormatId::Email,
];

/// `[pseudo]` as it is written.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Written {
    pub(crate) locale: Option<Language>,
    pub(crate) preset: Option<String>,
    pub(crate) accents: Option<bool>,
    pub(crate) longer: Option<u16>,
    pub(crate) brackets: Option<[String; 2]>,
    pub(crate) formats: Option<Vec<FormatId>>,
}
