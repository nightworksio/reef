//! What one engine is told for one locale: the level, what its API takes, and
//! how much one request may carry.

use reef_config::{Config, ContextPreset, Limits, PerRequest, Service};
use reef_model::{ContextLevel, Locale};

/// Who a payload is for, which decides what is put in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// A language model, which reads everything as text.
    Llm,
    /// A translation API, which takes the text and only what it has a
    /// parameter for.
    Mt(Takes),
}

/// What a translation API takes besides the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Takes {
    /// Text around it that is not translated, such as `DeepL`'s `context`.
    pub context: bool,
    /// A glossary of required translations.
    pub glossary: bool,
    /// How formally to address the reader.
    pub formality: bool,
}

impl Audience {
    /// The audience an engine of `service` is.
    #[must_use]
    pub fn of(service: &Service) -> Self {
        let takes = |context, glossary, formality| {
            Self::Mt(Takes {
                context,
                glossary,
                formality,
            })
        };
        match service {
            Service::Llm { .. } => Self::Llm,
            Service::Deepl => takes(true, true, true),
            Service::Google => takes(false, true, false),
            Service::Azure | Service::Libretranslate { .. } => takes(false, false, false),
        }
    }

    /// Whether it reads everything: a language model does.
    pub(crate) fn llm(self) -> bool {
        self == Self::Llm
    }

    /// Whether it takes text around the message.
    pub(crate) fn context(self) -> bool {
        match self {
            Self::Llm => true,
            Self::Mt(takes) => takes.context,
        }
    }

    /// Whether it takes a glossary.
    pub(crate) fn glossary(self) -> bool {
        match self {
            Self::Llm => true,
            Self::Mt(takes) => takes.glossary,
        }
    }

    /// Whether it takes a formality.
    pub(crate) fn formality(self) -> bool {
        match self {
            Self::Llm => true,
            Self::Mt(takes) => takes.formality,
        }
    }
}

/// How a payload for one engine and one locale is assembled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// How much it is told.
    pub level: ContextLevel,
    /// Who it is for.
    pub audience: Audience,
    /// What one request may carry.
    pub request: PerRequest,
    /// The most suggestions from the memory.
    pub suggestions: usize,
    /// The most places in the code.
    pub usages: usize,
    /// The lines of code shown on each side of a usage.
    pub lines: u32,
    /// The most other messages shown beside it.
    pub neighbours: usize,
}

impl Plan {
    /// What `preset` says for `audience` at `level`.
    ///
    /// | Preset | Language model | Translation API | Suggestions | Usages | Lines | Neighbours |
    /// |---|---|---|---|---|---|---|
    /// | `lean` | 1 500 tokens | 1 000 characters | 1 | 1 | 2 | 2 |
    /// | `standard` | 4 000 tokens | 2 000 characters | 3 | 3 | 3 | 6 |
    /// | `rich` | 12 000 tokens | 5 000 characters | 5 | 5 | 6 | 12 |
    #[must_use]
    pub fn preset(preset: ContextPreset, audience: Audience, level: ContextLevel) -> Self {
        let (tokens, chars, suggestions, usages, lines, neighbours) = match preset {
            ContextPreset::Lean => (1_500, 1_000, 1, 1, 2, 2),
            ContextPreset::Standard => (4_000, 2_000, 3, 3, 3, 6),
            ContextPreset::Rich => (12_000, 5_000, 5, 5, 6, 12),
        };
        Self {
            level,
            audience,
            request: if audience.llm() {
                PerRequest::Tokens(tokens)
            } else {
                PerRequest::Chars(chars)
            },
            suggestions,
            usages,
            lines,
            neighbours,
        }
    }

    /// The plan `config` makes for the engine `engine` translating into
    /// `locale`, or `None` when it has no such engine.
    ///
    /// The level is the locale's, and no more than the engine's
    /// `[context.engine.<id>] level`. Each limit is the first that is set of:
    /// the engine's own value, its preset, `[context]`'s value, and
    /// `[context]`'s preset. An engine that names a preset takes all of it.
    #[must_use]
    pub fn for_engine(config: &Config, engine: &str, locale: &Locale) -> Option<Self> {
        let service = &config.engines.get(engine)?.service;
        let own = config.context.engines.get(engine);
        let level = *config.context.levels.get(locale);
        let level = own
            .and_then(|own| own.level)
            .map_or(level, |most| level.min(most));
        let own = own.map(|own| own.limits).unwrap_or_default();
        let global = config.context.limits;
        let limits = if own.preset.is_some() {
            own
        } else {
            Limits {
                preset: global.preset,
                request: own.request.or(global.request),
                suggestions: own.suggestions.or(global.suggestions),
                usages: own.usages.or(global.usages),
                lines: own.lines.or(global.lines),
                neighbours: own.neighbours.or(global.neighbours),
            }
        };
        let preset = Self::preset(
            limits.preset.unwrap_or_default(),
            Audience::of(service),
            level,
        );
        let count = |set: Option<u32>, preset: usize| {
            set.map_or(preset, |set| usize::try_from(set).unwrap_or(usize::MAX))
        };
        Some(Self {
            request: limits.request.unwrap_or(preset.request),
            suggestions: count(limits.suggestions, preset.suggestions),
            usages: count(limits.usages, preset.usages),
            lines: limits.lines.unwrap_or(preset.lines),
            neighbours: count(limits.neighbours, preset.neighbours),
            ..preset
        })
    }
}
