//! What each layer serves (SPEC §3), and what a config asks for that a layer
//! cannot serve.
//!
//! Each layer serves everything the one before it does, so a feature is
//! described by the first layer that serves it alone, or by none where Reef
//! refuses it on every layer. Every setting that is not here is served on
//! every layer.

use lunarlight_doctor::{Finding, Location, Report};
use reef_model::ContextLevel;

use crate::read::place;
use crate::{Backend, Config, Layer, Per, Truth};

impl Layer {
    /// Every layer, each serving everything the one before it does.
    pub const ALL: [Self; 3] = [Self::Actions, Self::Serverless, Self::Container];

    /// Its name, as `layer` in `[project]` and `reef doctor --layer` write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Actions => "actions",
            Self::Serverless => "serverless",
            Self::Container => "container",
        }
    }

    /// Whether it serves `feature`.
    #[must_use]
    pub fn serves(self, feature: Feature) -> bool {
        feature.first().is_some_and(|first| self >= first)
    }
}

/// Something Reef does that not every layer serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Feature {
    /// A store that holds the truth, alone or beside the files.
    Store,
    /// Signing in to the deployed editor.
    SignIn,
    /// A store on Cloudflare, D1 or a Durable Object, which only a Worker
    /// reaches.
    Cloudflare,
    /// A SQLite or Postgres store, which the container reaches.
    Database,
    /// Screenshots of the running app, the context of level 3.
    Screenshots,
    /// The tools of a coding assistant over HTTP.
    Assistants,
    /// Workers KV as a store, which no layer serves: it cannot compare and
    /// set, so it never holds the truth.
    WorkersKv,
}

impl Feature {
    /// Every feature, in the order of SPEC §3's table.
    pub const ALL: [Self; 7] = [
        Self::Store,
        Self::SignIn,
        Self::Cloudflare,
        Self::Database,
        Self::Screenshots,
        Self::Assistants,
        Self::WorkersKv,
    ];

    /// The first layer that serves it. Every layer after it serves it too.
    /// `None` where no layer does, because Reef refuses it.
    #[must_use]
    pub const fn first(self) -> Option<Layer> {
        match self {
            Self::Store | Self::SignIn | Self::Cloudflare => Some(Layer::Serverless),
            Self::Database | Self::Screenshots | Self::Assistants => Some(Layer::Container),
            Self::WorkersKv => None,
        }
    }

    /// What it is.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Store => "a store that holds the truth",
            Self::SignIn => "signing in to the deployed editor",
            Self::Cloudflare => "a store on Cloudflare",
            Self::Database => "a SQLite or Postgres store",
            Self::Screenshots => "screenshots of the running app",
            Self::Assistants => "MCP over HTTP",
            Self::WorkersKv => "Workers KV as a store of truth",
        }
    }

    /// The settings that ask for it, as SPEC §3 names them.
    #[must_use]
    pub const fn settings(self) -> &'static str {
        match self {
            Self::Store => "`truth = \"store\"` or `\"hybrid\"` in `[project]`",
            Self::SignIn => "`auth` in `[editor]`",
            Self::Cloudflare => "`backend = \"d1\"` or `\"durable-object\"` in `[store]`",
            Self::Database => "`backend = \"sqlite\"` or `\"postgres\"` in `[store]`",
            Self::Assistants => "`http = true` in `[mcp]`",
            Self::Screenshots => "`level = 3` in `[context]` or `[context.locale.<tag>]`",
            Self::WorkersKv => "`backend = \"workers-kv\"` in `[store]`",
        }
    }

    /// Why a layer before the first cannot serve it.
    const fn why(self) -> &'static str {
        match self {
            Self::Store => {
                "The CLI and the Action keep the truth in the catalog files alone: nothing of theirs \
                 is there between two runs to keep it in."
            }
            Self::SignIn => {
                "Only a deployed editor signs people in; `reef edit` on this machine has no \
                 sign-in."
            }
            Self::Cloudflare => {
                "D1 and Durable Objects are Cloudflare's, and only a Worker reaches them."
            }
            Self::Database => {
                "A Worker reaches neither a SQLite file nor a Postgres server; the container \
                 keeps its state in one."
            }
            Self::Assistants => {
                "An assistant reaches `reef mcp` on this machine by its input and output, and a \
                 Worker has no checkout its tools could read."
            }
            Self::Screenshots => {
                "Screenshots are taken by Playwright, which runs in the container."
            }
            Self::WorkersKv => {
                "Workers KV cannot compare and set, so two people's moves would overwrite each \
                 other unseen."
            }
        }
    }

    /// What else to do, beside running Reef on a layer that serves it.
    const fn instead(self) -> &'static str {
        match self {
            Self::Store => "set `truth = \"files\"`",
            Self::SignIn => "remove `[editor]`, which `reef edit` does without",
            Self::Cloudflare | Self::Database => {
                "remove `backend` from `[store]`, so that the layer keeps its own store"
            }
            Self::Screenshots => "set the level to 2",
            Self::Assistants => "remove `http` from `[mcp]`, and use `reef mcp`",
            Self::WorkersKv => "set `backend` in `[store]` to `d1` or `durable-object`",
        }
    }
}

/// A feature a config asks for, and the setting that asks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// The feature.
    pub feature: Feature,
    /// The setting, as the keys that lead to it with dots between them, such
    /// as `context.locale.uk.level`.
    pub setting: String,
    /// The line it is written on, from one.
    pub line: u32,
    /// The column it starts at, from one, in characters.
    pub column: u32,
}

/// Every feature that `config`, read from `text`, asks for and that not every
/// layer serves, in the order `text` asks for them.
#[must_use]
pub fn asked(config: &Config, text: &str) -> Vec<Asked> {
    let mut paths = Vec::new();
    if config.truth != Truth::Files {
        paths.push((Feature::Store, "project/truth".to_owned()));
    }
    // A deployed editor's sign-in has a preset, which asks for nothing until
    // it is written.
    paths.push((Feature::SignIn, "editor/auth".to_owned()));
    if !config.people.is_empty() {
        paths.push((Feature::SignIn, "editor/people".to_owned()));
    }
    for way in config.providers.keys() {
        paths.push((Feature::SignIn, format!("editor/{}", way.name())));
    }
    // Without a backend, each layer keeps its own store.
    let store = match config.store.backend {
        Some(Backend::D1 | Backend::DurableObject) => Some(Feature::Cloudflare),
        Some(Backend::Sqlite | Backend::Postgres) => Some(Feature::Database),
        Some(Backend::WorkersKv) => Some(Feature::WorkersKv),
        Some(Backend::Files) | None => None,
    };
    if let Some(feature) = store {
        paths.push((feature, "store/backend".to_owned()));
    }
    if config.mcp.http {
        paths.push((Feature::Assistants, "mcp/http".to_owned()));
    }
    let levels = &config.context.levels;
    let defaulted = config
        .project
        .locales
        .iter()
        .any(|locale| !levels.locales.contains_key(locale));
    if levels.default == ContextLevel::Screenshots && defaulted {
        paths.push((Feature::Screenshots, "context/level".to_owned()));
    }
    for (locale, level) in &levels.locales {
        if *level == ContextLevel::Screenshots {
            let path = format!("context/locale/{locale}/level");
            paths.push((Feature::Screenshots, path));
        }
    }
    let mut asked: Vec<Asked> = paths
        .into_iter()
        .filter_map(|(feature, path)| {
            let (line, column) = place(text, &path)?;
            let setting = path.replace('/', ".");
            Some(Asked {
                feature,
                setting,
                line,
                column,
            })
        })
        .collect();
    asked.sort_by_key(|asked| (asked.line, asked.column));
    asked
}

/// That `layer` does not count a budget over `per`, where it does not.
fn uncounted(layer: Layer, per: Per) -> Option<Finding> {
    match (layer, per) {
        (Layer::Serverless, Per::Run) => Some(Finding::warn(
            "`context.budget` is one of a run, and a Worker has none, so a Worker asks no engine",
            "Cloudflare runs a Worker in many isolates and drops each as it likes, so what one \
             counts is no count of what was spent.",
            "set `per = \"month\"` or `per = \"day\"`, which a Worker counts in its store",
        )),
        (Layer::Actions, Per::Day | Per::Month) => Some(Finding::warn(
            "`context.budget` is one of several runs, and each run on the actions layer counts \
             its own",
            "Nothing is kept from one run to the next there, so each may spend all of it.",
            "set `per = \"run\"` with what one run may spend, or cap the key at the engine's own \
             service",
        )),
        _ => None,
    }
}

/// Adds to `report` each feature that `config`, read from `text` in the file
/// named `file`, asks for and that `layer` cannot serve, at the setting that
/// asks for it and with the first layer that serves it.
///
/// A `[context.budget]` that a layer cannot count is a warning. A Worker has no
/// run to count one by, and serves all but the engines; and nothing on the
/// actions layer counts one run with the next.
pub fn served(file: &str, text: &str, config: &Config, layer: Layer, report: &mut Report) {
    let mut add = |finding| report.push("layer", "The layer", finding);
    let name = layer.name();
    let mut unserved = 0_usize;
    for asked in asked(config, text) {
        let feature = asked.feature;
        if layer.serves(feature) {
            continue;
        }
        unserved = unserved.saturating_add(1);
        let Some(first) = feature.first().map(Layer::name) else {
            let finding = Finding::fail(
                format!(
                    "`{}` asks for {}, which no layer serves",
                    asked.setting,
                    feature.name()
                ),
                feature.why(),
                feature.instead(),
            );
            add(finding.at(Location::at_column(file, asked.line, asked.column)));
            continue;
        };
        let finding = Finding::fail(
            format!(
                "`{}` asks for {}, which the {name} layer cannot serve",
                asked.setting,
                feature.name()
            ),
            feature.why(),
            format!(
                "run Reef on the {first} layer, the first that serves it, with `layer = \
                 \"{first}\"` in `[project]`, or {}",
                feature.instead()
            ),
        );
        add(finding.at(Location::at_column(file, asked.line, asked.column)));
    }
    if let Some(finding) = config
        .budget
        .and_then(|budget| uncounted(layer, budget.per))
        && let Some((line, column)) = place(text, "context/budget")
    {
        unserved = unserved.saturating_add(1);
        add(finding.at(Location::at_column(file, line, column)));
    }
    if unserved == 0 {
        add(Finding::ok(format!(
            "the {name} layer serves everything {file} asks for"
        )));
    }
}
