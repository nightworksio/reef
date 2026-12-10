//! A project, and where its catalogs are.

use serde::{Deserialize, Serialize};

use crate::{Locale, StateMap, Syntax};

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
    /// The fields of a document's front matter that are translated, by name,
    /// in the order they are asked for. Only a document has front matter.
    pub front_matter: Vec<String>,
    /// How the states their format keeps are mapped to the workflow's, where it
    /// keeps any. Without one, the format's own map is used.
    pub states: Option<StateMap>,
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
    /// Apple's `.strings`, which Reef reads and does not write.
    Strings,
    /// Apple's `.stringsdict`, which Reef reads and does not write.
    Stringsdict,
    /// Flutter's ARB.
    Arb,
    /// Markdown and MDX.
    Markdown,
    /// Email templates: MJML and plain text.
    Email,
    /// fastlane's store listings.
    Fastlane,
}
