//! The states a translation goes through, and the presets for them.

use std::collections::BTreeMap;

use reef_model::State;
use serde::Deserialize;

/// The states a translation goes through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workflow {
    /// Every state, starting with `missing` and `outdated`.
    pub states: Vec<State>,
    /// The ways from one to another. A change of the source, which moves every
    /// translation to `outdated`, needs none.
    pub transitions: Vec<Transition>,
    /// The states each environment may ship. Any may go to one that is not
    /// here.
    pub ship: BTreeMap<String, Vec<State>>,
}

/// A way from one state to another.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    /// The state it leaves.
    pub from: State,
    /// The state it leads to.
    pub to: State,
    /// Who may make it. Without one anyone may, and so may an engine.
    pub role: Option<Role>,
}

/// What someone may do, in the locales they were given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// Translates.
    Translator,
    /// Reviews what others translated.
    Reviewer,
    /// Runs the project.
    Admin,
}

/// A workflow to start from.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Preset {
    Simple,
    Standard,
    Strict,
}

impl Preset {
    /// Its states, in the order a translation goes through them.
    pub(crate) fn states(self) -> Vec<State> {
        let states: &[&str] = match self {
            Self::Simple => &["done"],
            Self::Standard => &["machine", "reviewed", "approved"],
            Self::Strict => &["machine", "reviewed", "reviewed-twice", "approved"],
        };
        states.iter().map(|id| State::new(*id)).collect()
    }

    /// Its transitions. What a person translates themselves is not first
    /// `machine`.
    pub(crate) fn transitions(self) -> Vec<Transition> {
        use Role::{Reviewer, Translator};
        let (first, later): (&[_], &[_]) = match self {
            Self::Simple => (&[("done", None)], &[]),
            Self::Standard => (
                &[("machine", None), ("reviewed", Some(Translator))],
                &[("machine", "reviewed"), ("reviewed", "approved")],
            ),
            Self::Strict => (
                &[("machine", None), ("reviewed", Some(Translator))],
                &[
                    ("machine", "reviewed"),
                    ("reviewed", "reviewed-twice"),
                    ("reviewed-twice", "approved"),
                ],
            ),
        };
        let way = |from: &str, to: &str, role| Transition {
            from: State::new(from),
            to: State::new(to),
            role,
        };
        [State::MISSING, State::OUTDATED]
            .iter()
            .flat_map(|from| first.iter().map(|(to, role)| way(from, to, *role)))
            .chain(later.iter().map(|(from, to)| way(from, to, Some(Reviewer))))
            .collect()
    }
}
