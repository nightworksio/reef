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
    /// What Laravel puts before `::` in their keys, as the service provider
    /// that loads them registers it. Without it, [`module_namespace`] says.
    pub namespace: Option<String>,
    /// The fields of a document's front matter that are translated, by name,
    /// in the order they are asked for. Only a document has front matter.
    pub front_matter: Vec<String>,
    /// How the states their format keeps are mapped to the workflow's, where it
    /// keeps any. Without one, the format's own map is used.
    pub states: Option<StateMap>,
}

impl CatalogFiles {
    /// What is before `::` in the keys of a file whose language's directory
    /// is in `directory`: this catalog's own namespace, or that of the
    /// directory.
    #[must_use]
    pub fn module(&self, directory: &str) -> Option<String> {
        self.namespace
            .clone()
            .or_else(|| module_namespace(directory))
    }
}

/// The directories that hold modules, each with catalogs of its own.
const MODULES: [&str; 4] = ["app-modules", "modules", "packages", "vendor"];

/// The namespace that the directory a language's directory is in gives its
/// files, where that is a module's or a package's own.
///
/// A module's is its name in lower case, as nwidart's modules register it:
/// `tax` for `Modules/Tax/Resources/lang`. That is a guess where the module
/// registers its own. A package's, in `lang/vendor/courier`, is the name of its
/// directory as it is written, which is where Laravel looks for it.
#[must_use]
pub fn module_namespace(directory: &str) -> Option<String> {
    let is = |name: &str, names: &[&str]| names.contains(&name.to_lowercase().as_str());
    let mut directories = directory
        .rsplit('/')
        .skip_while(|name| is(name, &["", "lang", "resources"]));
    let module = directories.next()?;
    let parent = directories.next()?;
    if parent == "vendor" {
        return Some(module.to_owned());
    }
    is(parent, &MODULES).then(|| module.to_lowercase())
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
    /// The TOML catalogs of a Lunarlight crate, in `MessageFormat` 2.
    Lunarlight,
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
            Self::Strings => "strings",
            Self::Stringsdict => "stringsdict",
            Self::Arb => "arb",
            Self::Markdown => "markdown",
            Self::Email => "email",
            Self::Fastlane => "fastlane",
            Self::Lunarlight => "lunarlight",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modules_directory_gives_its_files_their_namespace() {
        for (directory, expected) in [
            ("Modules/Tax/Resources/lang", Some("tax")),
            ("app-modules/Tax/lang", Some("tax")),
            ("packages/acme/resources/lang/", Some("acme")),
            ("lang/vendor/Courier", Some("Courier")),
            ("app/Tax/lang", None),
            ("Modules", None),
            ("lang", None),
            ("", None),
        ] {
            assert_eq!(
                module_namespace(directory).as_deref(),
                expected,
                "{directory}"
            );
        }
    }

    #[test]
    fn a_catalogs_own_namespace_goes_before_that_of_its_directory() {
        let mut files = CatalogFiles {
            format: FormatId::LaravelPhp,
            path: "Modules/Tax/lang/{locale}/*.php".to_owned(),
            source: None,
            syntax: Syntax::Plain,
            namespace: None,
            front_matter: Vec::new(),
            states: None,
        };
        assert_eq!(files.module("Modules/Tax/lang").as_deref(), Some("tax"));
        assert_eq!(files.module("lang"), None);
        files.namespace = Some("vat".to_owned());
        assert_eq!(files.module("Modules/Tax/lang").as_deref(), Some("vat"));
    }

    #[test]
    fn a_format_is_named_as_reef_toml_names_it() {
        use serde::de::IntoDeserializer;
        use serde::de::value::{Error, StrDeserializer};

        use FormatId::{
            Android, Arb, Email, Fastlane, I18next, IcuJson, LaravelJson, LaravelPhp, Lunarlight,
            Markdown, Po, Strings, Stringsdict, VueI18n, Xcstrings, Xliff,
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
            Strings,
            Stringsdict,
            Arb,
            Markdown,
            Email,
            Fastlane,
            Lunarlight,
        ];
        for format in all {
            let name: StrDeserializer<'_, Error> = format.name().into_deserializer();
            assert_eq!(FormatId::deserialize(name), Ok(format));
        }
    }
}
