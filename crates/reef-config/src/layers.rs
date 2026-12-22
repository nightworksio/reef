//! What each layer serves (SPEC §3), and what a config asks for that a layer
//! cannot serve.
//!
//! Each layer serves everything the one before it does, so a feature is
//! described by the first layer that serves it alone. Every setting that is
//! not here is served on every layer.

use lunarlight_doctor::{Finding, Location, Report};
use reef_model::ContextLevel;

use crate::read::place;
use crate::{Config, Layer, Truth};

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
        self >= feature.first()
    }
}

/// Something Reef does that not every layer serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Feature {
    /// A store that holds the truth, alone or beside the files.
    Store,
    /// Signing in to the deployed editor.
    SignIn,
    /// Screenshots of the running app, the context of level 3.
    Screenshots,
}

impl Feature {
    /// Every feature, in the order of SPEC §3's table.
    pub const ALL: [Self; 3] = [Self::Store, Self::SignIn, Self::Screenshots];

    /// The first layer that serves it. Every layer after it serves it too.
    #[must_use]
    pub const fn first(self) -> Layer {
        match self {
            Self::Store | Self::SignIn => Layer::Serverless,
            Self::Screenshots => Layer::Container,
        }
    }

    /// What it is.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Store => "a store that holds the truth",
            Self::SignIn => "signing in to the deployed editor",
            Self::Screenshots => "screenshots of the running app",
        }
    }

    /// The settings that ask for it, as SPEC §3 names them.
    #[must_use]
    pub const fn settings(self) -> &'static str {
        match self {
            Self::Store => "`truth = \"store\"` or `\"hybrid\"` in `[project]`",
            Self::SignIn => "`auth` in `[editor]`",
            Self::Screenshots => "`level = 3` in `[context]` or `[context.locale.<tag>]`",
        }
    }

    /// Why a layer before the first cannot serve it.
    const fn why(self) -> &'static str {
        match self {
            Self::Store => {
                "The CLI and the Action keep the truth in the catalog files alone; a store is a \
                 database, on Workers or in the container."
            }
            Self::SignIn => {
                "Only a deployed editor signs people in; `reef edit` on this machine has no \
                 sign-in."
            }
            Self::Screenshots => {
                "Screenshots are taken by Playwright, which runs in the container."
            }
        }
    }

    /// What else to do, beside running Reef on a layer that serves it.
    const fn instead(self) -> &'static str {
        match self {
            Self::Store => "set `truth = \"files\"`",
            Self::SignIn => "remove `auth`, which `reef edit` does without",
            Self::Screenshots => "set the level to 2",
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

/// Adds to `report` each feature that `config`, read from `text` in the file
/// named `file`, asks for and that `layer` cannot serve, at the setting that
/// asks for it and with the first layer that serves it.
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
        let first = feature.first().name();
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
    if unserved == 0 {
        add(Finding::ok(format!(
            "the {name} layer serves everything {file} asks for"
        )));
    }
}
