//! What a valid `reef.toml` says, with every default filled in.

use std::collections::BTreeMap;

use reef_model::{ContextLevel, Locale, Project};
use serde::{Deserialize, Serialize};

use crate::{Callee, Workflow};

/// A project's whole configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// The project, its catalogs and its code.
    pub project: Project,
    /// Where the truth about a translation is.
    pub truth: Truth,
    /// What Reef runs as.
    pub layer: Layer,
    /// What the code uses to show text.
    pub frameworks: Vec<Framework>,
    /// How text in the code itself is looked for.
    pub hardcoded: Hardcoded,
    /// How the code is read for the keys it uses.
    pub scan: Scan,
    /// How much a translator or an engine is told.
    pub context: PerLocale<ContextLevel>,
    /// What a run may cost. Without one, it stops when it is done.
    pub budget: Option<Budget>,
    /// The engines, by their ids.
    pub engines: BTreeMap<String, Engine>,
    /// Who translates, in turn: the first proposes, and each one after it
    /// reviews and repairs.
    pub route: PerLocale<Vec<Proposer>>,
    /// The states a translation goes through.
    pub workflow: Workflow,
    /// How strict the gate is.
    pub checks: Checks,
    /// The glossary's file.
    pub glossary: String,
    /// How translators sign in to a deployed editor.
    pub auth: Vec<SignIn>,
}

/// A setting that a locale may have its own value of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerLocale<T> {
    /// The value for every other locale.
    pub default: T,
    /// The locales with a value of their own.
    pub locales: BTreeMap<Locale, T>,
}

impl<T> PerLocale<T> {
    /// The value for `locale`.
    #[must_use]
    pub fn get(&self, locale: &Locale) -> &T {
        self.locales.get(locale).unwrap_or(&self.default)
    }
}

/// Where the truth about a translation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Truth {
    /// The catalog files in git.
    #[default]
    Files,
    /// The store, which files are exported from.
    Store,
    /// Both, kept in step.
    Hybrid,
}

/// What Reef runs as. Each layer serves everything the one before it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layer {
    /// The binary, on a machine or in GitHub Actions.
    #[default]
    Actions,
    /// Cloudflare Workers.
    Serverless,
    /// The container image.
    Container,
}

/// What code uses to show text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Framework {
    /// Laravel's `__()` and its relatives.
    Laravel,
    /// Blade templates.
    Blade,
    /// vue-i18n.
    VueI18n,
    /// i18next.
    I18next,
    /// The `rust-i18n` crate.
    RustI18n,
    /// Fluent, in Rust.
    Fluent,
}

impl Framework {
    /// Every framework.
    pub const ALL: [Self; 6] = [
        Self::Laravel,
        Self::Blade,
        Self::VueI18n,
        Self::I18next,
        Self::RustI18n,
        Self::Fluent,
    ];
}

/// How text in the code itself is looked for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Hardcoded {
    /// Whether it is.
    pub enabled: bool,
    /// The files it is not looked for in, as globs.
    pub ignore: Vec<String>,
}

impl Default for Hardcoded {
    fn default() -> Self {
        Self {
            enabled: true,
            ignore: Vec::new(),
        }
    }
}

/// How the code is read for the keys it uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    /// The files that are passed over, as globs from the project's root, beside
    /// those of the presets. `*` is any part of a name and `**` any
    /// directories.
    pub ignore: Vec<String>,
    /// The kinds of files that are passed over without naming them.
    pub ignore_presets: Vec<IgnorePreset>,
    /// The keys code builds when it runs, which count as used. `*` in one is
    /// any text: `errors.*`.
    pub dynamic: Vec<String>,
    /// Whether the keys a framework looks up itself count as used, such as
    /// Laravel's `validation.*`.
    pub dynamic_presets: bool,
    /// What else takes a key, beside what each framework is known to call.
    pub calls: Vec<Call>,
    /// Whether a text in code that has the shape of a key, outside a call
    /// that takes one, counts as a use of it: a key handed to a helper, or
    /// kept in an array, before it is looked up.
    pub mentions: bool,
}

impl Default for Scan {
    fn default() -> Self {
        Self {
            ignore: Vec::new(),
            ignore_presets: IgnorePreset::ALL.to_vec(),
            dynamic: Vec::new(),
            dynamic_presets: true,
            calls: Vec::new(),
            mentions: true,
        }
    }
}

/// A kind of file whose keys are not the app's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IgnorePreset {
    /// What Composer installs: `vendor/`.
    Vendor,
    /// What npm installs: `node_modules/`.
    NodeModules,
    /// What a build writes: `dist/`, `build/`, `target/`, `public/build/`,
    /// compiled views and minified scripts.
    Build,
    /// What is in a directory whose name starts with a dot, such as `.git/`.
    Hidden,
    /// Tests: `tests/`, `__tests__/`, `*.test.*`, `*.spec.*` and `*Test.php`.
    /// A key a test names is not one the app shows.
    Tests,
}

impl IgnorePreset {
    /// Every preset.
    pub const ALL: [Self; 5] = [
        Self::Vendor,
        Self::NodeModules,
        Self::Build,
        Self::Hidden,
        Self::Tests,
    ];
}

/// Something more that code calls with a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The framework whose keys it looks up.
    pub framework: Framework,
    /// What is called.
    pub callee: Callee,
    /// Which argument is the key, from 0. An element's is its attribute.
    pub key: usize,
}

/// What one run may cost, in tokens. It stops cleanly when that is spent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// The most tokens.
    pub per_run: u64,
}

/// Something that proposes translations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    /// What it asks.
    pub service: Service,
    /// The name its key is read from the environment by. Never the key.
    pub variable: Option<String>,
}

/// What an engine asks for a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Service {
    /// A language model.
    Llm {
        /// Who runs it.
        provider: Provider,
        /// Its name.
        model: String,
    },
    /// `DeepL`.
    Deepl,
    /// Google Cloud Translation.
    Google,
    /// Azure AI Translator.
    Azure,
    /// `LibreTranslate`.
    Libretranslate {
        /// Where it runs.
        url: String,
    },
}

/// Who runs a language model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provider {
    /// Anthropic.
    Anthropic,
    /// `OpenAI`.
    Openai,
    /// Mistral.
    Mistral,
    /// Anything with `OpenAI`'s API, such as Ollama.
    OpenaiCompatible {
        /// Where it runs.
        url: String,
    },
}

/// Who proposes a translation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Proposer {
    /// A person, through the editor's queue.
    Human,
    /// The engine with this id.
    Engine(String),
}

/// How strict the gate is.
#[derive(Debug, Clone, PartialEq)]
pub struct Checks {
    /// The checks `reef.toml` sets. [`Checks::severity`] knows the others.
    pub set: BTreeMap<Check, PerLocale<Severity>>,
    /// How many times as long as its source a translation may be.
    pub max_ratio: f64,
}

impl Checks {
    /// What becomes of a translation in `locale` that fails `check`.
    #[must_use]
    pub fn severity(&self, check: Check, locale: &Locale) -> Severity {
        self.set
            .get(&check)
            .map_or_else(|| check.preset(), |set| *set.get(locale))
    }
}

/// A rule of the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Check {
    /// A message is not translated.
    Missing,
    /// No code uses a key.
    Unused,
    /// A key is in a translation and not in the source.
    Orphans,
    /// The source has changed since.
    Outdated,
    /// The placeholders are not the source's.
    Placeholders,
    /// The markup is not the source's.
    Markup,
    /// The text breaks its own syntax.
    Syntax,
    /// The plural categories are not the locale's.
    Plurals,
    /// A term is not translated as the glossary says.
    Glossary,
    /// The reader is addressed otherwise than the style guide says.
    Formality,
    /// The text is too long.
    Length,
    /// The code holds text of its own.
    Hardcoded,
}

impl Check {
    /// Its name in `[checks]`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Unused => "unused",
            Self::Orphans => "orphans",
            Self::Outdated => "outdated",
            Self::Placeholders => "placeholders",
            Self::Markup => "markup",
            Self::Syntax => "syntax",
            Self::Plurals => "plurals",
            Self::Glossary => "glossary",
            Self::Formality => "formality",
            Self::Length => "length",
            Self::Hardcoded => "hardcoded",
        }
    }

    /// How serious it is when `reef.toml` does not say: an error for what
    /// would show a user something broken, and a warning for the rest.
    pub(crate) const fn preset(self) -> Severity {
        match self {
            Self::Placeholders | Self::Markup | Self::Syntax | Self::Plurals | Self::Glossary => {
                Severity::Error
            }
            _ => Severity::Warn,
        }
    }
}

/// What becomes of a failed check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// It is not run.
    Off,
    /// It is reported.
    Warn,
    /// It fails the gate.
    Error,
}

/// A way to sign in to a deployed editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SignIn {
    /// A link sent by email.
    MagicLink,
    /// A link made for one person.
    Invite,
    /// GitHub.
    Github,
    /// GitLab.
    Gitlab,
    /// Forgejo.
    Forgejo,
    /// Any provider that speaks OIDC.
    Oidc,
}
