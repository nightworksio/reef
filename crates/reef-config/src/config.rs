//! What a valid `reef.toml` says, with every default filled in.

use std::collections::BTreeMap;

use reef_model::{ContextLevel, FormatId, Locale, Project};
use serde::{Deserialize, Serialize};

use crate::Workflow;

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
    /// How much a translator or an engine is told.
    pub context: PerLocale<ContextLevel>,
    /// What a run may cost. Without one, it stops when it is done.
    pub budget: Option<Budget>,
    /// The engines, by their ids.
    pub engines: BTreeMap<String, Engine>,
    /// Who translates, in turn: the first proposes, and each one after it
    /// reviews and repairs.
    pub route: PerLocale<Vec<Proposer>>,
    /// The states a translation goes through, and who moves it, by locale.
    pub workflow: PerLocale<Workflow>,
    /// Where the record of each translation's state is kept, and whether a
    /// catalog's own states or that record are believed.
    pub states: States,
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

/// Where the record of each translation's state is kept, and who is believed
/// about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct States {
    /// The directory of the state sidecars, from the project's root. They
    /// hold the record in `files` mode, and the store does otherwise.
    pub dir: String,
    /// Who holds the state of the translations in a format, for the formats
    /// `reef.toml` sets it for. [`States::authority`] knows the others.
    pub authority: BTreeMap<FormatId, Authority>,
}

impl States {
    /// Who holds the state of the translations in `format`.
    #[must_use]
    pub fn authority(&self, format: FormatId) -> Authority {
        self.authority
            .get(&format)
            .copied()
            .unwrap_or(Authority::preset(format))
    }
}

impl Default for States {
    fn default() -> Self {
        Self {
            dir: ".reef/state".to_owned(),
            authority: BTreeMap::new(),
        }
    }
}

/// Who is believed about where a translation stands, for a format that
/// writes states of its own beside Reef's record of them.
///
/// A format's states are fewer than a workflow's: PO says only whether a
/// message is fuzzy. So the record keeps the finer state for as long as the
/// file says what that state is written as, whoever is believed. They differ
/// only where the file says something else: someone moved the translation
/// in the file, or the record moved without the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Authority {
    /// The file wins. The record follows it, and says so.
    File,
    /// The record wins. The file is put right when the message is next
    /// written, and until then that is said.
    Sidecar,
    /// Neither: it is a conflict, for someone to settle.
    Both,
}

impl Authority {
    /// Who is believed when `reef.toml` does not say: both, for a format
    /// that writes states, and the record for one that writes none.
    #[must_use]
    pub const fn preset(format: FormatId) -> Self {
        if Self::keeps_states(format) {
            Self::Both
        } else {
            Self::Sidecar
        }
    }

    /// Whether files of `format` write a state for each translation.
    #[must_use]
    pub const fn keeps_states(format: FormatId) -> bool {
        matches!(format, FormatId::Po | FormatId::Xliff)
    }

    /// Its name in `[state.authority]`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Sidecar => "sidecar",
            Self::Both => "both",
        }
    }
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
