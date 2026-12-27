//! `[typed]`: what `reef typed` writes for each language, with the presets.

use reef_model::FormatId;
use serde::Deserialize;

use crate::Framework;

/// What `reef typed` writes: the types of the keys of the source catalogs, for
/// each language the code that looks them up is written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    /// The languages written when `reef typed` is not told which: those
    /// `[typed]` sets, or else each whose catalogs the project has. Rust is
    /// written only where it is asked for.
    pub languages: Vec<TypedLanguage>,
    /// `[typed.ts]`.
    pub ts: TypedTs,
    /// `[typed.php]`.
    pub php: TypedPhp,
    /// `[typed.rust]`.
    pub rust: TypedRust,
}

/// A language `reef typed` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TypedLanguage {
    /// TypeScript: a `.d.ts`.
    Ts,
    /// PHP: a class of constants and a `PHPStan` stub.
    Php,
    /// Rust: a module of functions.
    Rust,
}

impl TypedLanguage {
    /// Every language, in the order they are written.
    pub const ALL: [Self; 3] = [Self::Ts, Self::Php, Self::Rust];

    /// Its name in `reef.toml` and after `reef typed --lang`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ts => "ts",
            Self::Php => "php",
            Self::Rust => "rust",
        }
    }

    /// The language named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.name() == name)
    }
}

/// `[typed.ts]`: a `.d.ts` that augments the types of vue-i18n and i18next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedTs {
    /// The file, from the project's root.
    pub out: String,
    /// The catalogs whose keys it holds, by their format.
    pub formats: Vec<FormatId>,
    /// The libraries whose types it augments: `vue-i18n`, `i18next` or both.
    /// Without it, those whose formats the project's catalogs are in.
    pub frameworks: Vec<Framework>,
    /// i18next's `defaultNS`: the namespace of a key that names none.
    pub namespace: String,
}

/// `[typed.php]`: a class with a constant for each key, and a `PHPStan` stub that
/// holds Laravel's helpers to those keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedPhp {
    /// The class's file, from the project's root.
    pub out: String,
    /// The stub's file, from the project's root, for `stubFiles` in
    /// `phpstan.neon`.
    pub stub: String,
    /// The class, with its namespace: `App\Lang\Keys`.
    pub class: String,
    /// The catalogs whose keys it holds, by their format.
    pub formats: Vec<FormatId>,
}

/// `[typed.rust]`: a module with a function for each key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedRust {
    /// The module's file, from the project's root.
    pub out: String,
    /// The catalogs whose keys it holds, by their format.
    pub formats: Vec<FormatId>,
}

/// The formats a TypeScript app's catalogs are in.
pub(crate) const TS_FORMATS: [FormatId; 3] =
    [FormatId::I18next, FormatId::VueI18n, FormatId::IcuJson];

/// The formats of Laravel's catalogs.
pub(crate) const PHP_FORMATS: [FormatId; 2] = [FormatId::LaravelPhp, FormatId::LaravelJson];

/// Every format whose messages code looks up by key: all but documents and
/// store listings, whose keys are places in a file.
pub(crate) const RUST_FORMATS: [FormatId; 12] = [
    FormatId::LaravelPhp,
    FormatId::LaravelJson,
    FormatId::I18next,
    FormatId::VueI18n,
    FormatId::IcuJson,
    FormatId::Po,
    FormatId::Xliff,
    FormatId::Android,
    FormatId::Xcstrings,
    FormatId::Strings,
    FormatId::Stringsdict,
    FormatId::Arb,
];

/// The frameworks whose types a `.d.ts` augments, each with the format of its
/// catalogs.
pub(crate) const TS_FRAMEWORKS: [(Framework, FormatId); 2] = [
    (Framework::VueI18n, FormatId::VueI18n),
    (Framework::I18next, FormatId::I18next),
];

/// The class the PHP constants are in where none is named.
pub(crate) const PHP_CLASS: &str = "App\\Lang\\Keys";

/// `[typed]` as it is written.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    pub(crate) ts: Option<WrittenTs>,
    pub(crate) php: Option<WrittenPhp>,
    pub(crate) rust: Option<WrittenRust>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenTs {
    pub(crate) out: Option<String>,
    pub(crate) formats: Option<Vec<FormatId>>,
    pub(crate) frameworks: Option<Vec<Framework>>,
    pub(crate) namespace: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenPhp {
    pub(crate) out: Option<String>,
    pub(crate) stub: Option<String>,
    pub(crate) class: Option<String>,
    pub(crate) formats: Option<Vec<FormatId>>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenRust {
    pub(crate) out: Option<String>,
    pub(crate) formats: Option<Vec<FormatId>>,
}
