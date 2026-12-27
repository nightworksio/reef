//! The states a translation goes through, who moves it, and the presets for
//! them.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{Role, State};
use serde::Deserialize;

/// The states a translation in one locale goes through, and who moves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workflow {
    /// Every state, starting with `missing` and `outdated`.
    pub states: Vec<State>,
    /// The ways from one to another. A change of the source, which moves every
    /// translation to [`source_changed`](Self::source_changed), needs none.
    pub transitions: Vec<Transition>,
    /// Every role, with the roles it includes: whoever holds it may make
    /// their transitions too.
    pub roles: BTreeMap<Role, BTreeSet<Role>>,
    /// The state an engine's translation lands in. Without one, no engine's
    /// translation is kept.
    pub machine: Option<State>,
    /// The state a translation moves to when its source changes.
    pub source_changed: State,
    /// The state of a translation that is in its catalog without a record of
    /// where it stands: one written before Reef kept records, or by hand. It
    /// is `machine` unless set, as nobody is known to have looked at it, or
    /// the last state where there is no `machine`.
    pub untracked: State,
    /// The states each environment may ship. Any may go to one that is not
    /// here.
    pub ship: BTreeMap<String, Vec<State>>,
    /// Who wrote a translation Reef cannot name the writer of, as one changed
    /// in its catalog outside Reef, may be, for a move that needs someone
    /// else.
    pub unknown_author: UnknownAuthor,
    /// Which people may make a transition without a role.
    pub open_to: OpenTo,
}

/// Which people a transition without a role is open to, beside every engine:
/// `[workflow] open_to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenTo {
    /// Whoever holds the translator's role, or one that includes it: whoever
    /// is let in without a role reads and comments. Every preset.
    #[default]
    Translators,
    /// Whoever is let in, with a role or none, as where a community
    /// translates.
    Anyone,
}

/// Who an author Reef cannot name may be: `[workflow] unknown_author`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UnknownAuthor {
    /// Nobody who moves it: such a text blocks no move, and its change is
    /// git's to review. The `simple` and `standard` presets.
    #[default]
    Nobody,
    /// Anyone, the one who moves it too: a move that needs someone else is
    /// refused until a person Reef knows saves the text. The `strict` preset.
    Anyone,
}

impl Workflow {
    /// Every state a translation in `from` can be moved to, in any number of
    /// transitions by anyone, `from` among them.
    ///
    /// ```
    /// # use reef_model::State;
    /// let text = "[project]\nsource = \"en\"\n[workflow]\npreset = \"simple\"\n";
    /// let config = reef_config::read("reef.toml", text)?;
    /// let reached = config.workflow.default.reachable(&State::new("missing"));
    /// assert_eq!(reached.len(), 2);
    /// assert!(reached.contains(&State::new("done")));
    /// # Ok::<(), reef_config::Errors>(())
    /// ```
    #[must_use]
    pub fn reachable(&self, from: &State) -> BTreeSet<State> {
        closure(from.clone(), |state| {
            self.transitions
                .iter()
                .filter(|way| &way.from == state)
                .map(|way| way.to.clone())
                .collect()
        })
    }

    /// Whether whoever holds `held` may make a transition that needs
    /// `needed`: it is that role, or includes it, at any depth.
    #[must_use]
    pub fn holds(&self, held: &Role, needed: &Role) -> bool {
        closure(held.clone(), |role| {
            self.roles
                .get(role)
                .into_iter()
                .flatten()
                .cloned()
                .collect()
        })
        .contains(needed)
    }

    /// The role a person needs to make the transition `way`: its own, and
    /// for one without, the translator's unless it is open to anyone. An
    /// engine holds no role, and makes one without.
    #[must_use]
    pub fn needs(&self, way: &Transition) -> Option<Role> {
        let translator = || Role::new(Role::TRANSLATOR);
        let closed = self.open_to == OpenTo::Translators;
        way.role.clone().or_else(|| closed.then(translator))
    }

    /// The transition from `from` to `to`, where there is one.
    #[must_use]
    pub fn transition(&self, from: &State, to: &State) -> Option<&Transition> {
        self.transitions
            .iter()
            .find(|way| &way.from == from && &way.to == to)
    }
}

/// `start`, and everything `step` leads to from it, in any number of steps.
fn closure<T: Ord + Clone>(start: T, step: impl Fn(&T) -> Vec<T>) -> BTreeSet<T> {
    let mut reached = BTreeSet::from([start.clone()]);
    let mut next = vec![start];
    while let Some(at) = next.pop() {
        for to in step(&at) {
            if reached.insert(to.clone()) {
                next.push(to);
            }
        }
    }
    reached
}

/// A way from one state to another.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    /// The state it leaves.
    pub from: State,
    /// The state it leads to.
    pub to: State,
    /// Who may make it. Without one an engine may, and so may whoever
    /// [`open_to`](Workflow::open_to) says.
    pub role: Option<Role>,
    /// Whether whoever makes it must be someone other than who made the move
    /// before it: the second pair of eyes.
    #[serde(default)]
    pub someone_else: bool,
}

/// The roles of every project: a translator, a reviewer who may translate,
/// and an admin who may review.
pub(crate) fn roles() -> BTreeMap<Role, BTreeSet<Role>> {
    let role = Role::new;
    BTreeMap::from([
        (role(Role::TRANSLATOR), BTreeSet::new()),
        (
            role(Role::REVIEWER),
            BTreeSet::from([role(Role::TRANSLATOR)]),
        ),
        (role(Role::ADMIN), BTreeSet::from([role(Role::REVIEWER)])),
    ])
}

/// A preset's transitions out of `missing` and `outdated`: where to, and the
/// role it needs.
type First = &'static [(&'static str, Option<&'static str>)];

/// A preset's later transitions: from, to, and whether it needs someone else.
type Later = &'static [(&'static str, &'static str, bool)];

/// A workflow to start from.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Preset {
    /// One step: whoever translates, a person or an engine, is trusted.
    Simple,
    /// An engine's translation is reviewed, and then approved.
    Standard,
    /// Two people review, the second someone other than the first.
    Strict,
}

impl Preset {
    /// Who an author Reef cannot name may be.
    pub(crate) const fn unknown_author(self) -> UnknownAuthor {
        match self {
            Self::Simple | Self::Standard => UnknownAuthor::Nobody,
            Self::Strict => UnknownAuthor::Anyone,
        }
    }

    /// Its states, in the order a translation goes through them.
    pub(crate) fn states(self) -> Vec<State> {
        let states: &[&str] = match self {
            Self::Simple => &["done"],
            Self::Standard => &["machine", "reviewed", "approved"],
            Self::Strict => &["machine", "reviewed", "reviewed-twice", "approved"],
        };
        states.iter().map(|id| State::new(*id)).collect()
    }

    /// The state an engine's translation lands in.
    pub(crate) fn machine(self) -> State {
        State::new(match self {
            Self::Simple => "done",
            Self::Standard | Self::Strict => "machine",
        })
    }

    /// Its transitions. What a person translates themselves is not first
    /// `machine`, and each later one is a reviewer's, made by someone else
    /// where the preset asks for two people.
    pub(crate) fn transitions(self) -> Vec<Transition> {
        let (first, later): (First, Later) = match self {
            Self::Simple => (&[("done", None)], &[]),
            Self::Standard => (
                &[("machine", None), ("reviewed", Some(Role::TRANSLATOR))],
                &[
                    ("machine", "reviewed", false),
                    ("reviewed", "approved", false),
                ],
            ),
            Self::Strict => (
                &[("machine", None), ("reviewed", Some(Role::TRANSLATOR))],
                &[
                    ("machine", "reviewed", false),
                    ("reviewed", "reviewed-twice", true),
                    ("reviewed-twice", "approved", true),
                ],
            ),
        };
        let way = |from: &str, to: &str, role: Option<&str>, someone_else| Transition {
            from: State::new(from),
            to: State::new(to),
            role: role.map(Role::new),
            someone_else,
        };
        [State::MISSING, State::OUTDATED]
            .iter()
            .flat_map(|from| first.iter().map(|(to, role)| way(from, to, *role, false)))
            .chain(
                later
                    .iter()
                    .map(|(from, to, other)| way(from, to, Some(Role::REVIEWER), *other)),
            )
            .collect()
    }
}
