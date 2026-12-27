//! Reading `[workflow]`: the preset, what the project and each locale add to
//! it, and whether the result is a workflow a translation can go through.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{Role, State};

use super::Reader;
use crate::PerLocale;
use crate::file::{self, Language};
use crate::workflow::{self, OpenTo, Preset, Transition, UnknownAuthor, Workflow};

/// Every role, with the roles it includes.
type Roles = BTreeMap<Role, BTreeSet<Role>>;

/// A workflow as it is put together, with the path each part was written at,
/// for the mistakes found once it is whole.
#[derive(Clone)]
struct Draft {
    /// Where the workflow starts: the table that names its preset, or the
    /// project's for a locale that adds to the project's.
    start: String,
    states: Vec<(State, String)>,
    transitions: Vec<Transition>,
    machine: Option<(State, String)>,
    source_changed: (State, String),
    untracked: Option<(State, String)>,
    unknown_author: UnknownAuthor,
    open_to: OpenTo,
    ship: BTreeMap<String, Vec<State>>,
}

impl Reader<'_> {
    /// The project's workflow and each locale's.
    ///
    /// The project's is its preset with what it adds; a project that names
    /// states and no preset has only its own. A locale's is the project's
    /// with what the locale adds, or, where the locale names a preset, that
    /// preset with what it adds. The roles are the project's in every one.
    pub(super) fn workflow(&mut self, mut written: file::Workflow) -> PerLocale<Workflow> {
        let named = std::mem::take(&mut written.role);
        let sections = std::mem::take(&mut written.locale);
        let roles = self.roles(&named);
        let project = self.draft("workflow", None, written, &roles);
        let default = self.whole(project.clone(), &roles);
        let mut locales = Vec::new();
        for (Language(locale), section) in sections {
            let path = format!("workflow/locale/{locale}");
            if !section.role.is_empty() {
                self.wrong(
                    &format!("{path}/role"),
                    "a locale has no roles of its own",
                    "move them to the project's `[[workflow.role]]`",
                );
            }
            if !section.locale.is_empty() {
                self.wrong(
                    &format!("{path}/locale"),
                    "a locale has no locales of its own",
                    "move them to `[workflow.locale]`",
                );
            }
            let base = section.preset.is_none().then_some(&project);
            let draft = self.draft(&path, base, section, &roles);
            let workflow = self.whole(draft, &roles);
            locales.push((Language(locale), workflow));
        }
        let workflows = PerLocale {
            default,
            locales: self.locales("workflow/locale", locales.into_iter()),
        };
        self.granted(&named, &workflows);
        workflows
    }

    /// The roles of every project, and those `[[workflow.role]]` adds.
    fn roles(&mut self, named: &[file::NamedRole]) -> Roles {
        let mut roles = workflow::roles();
        for (index, role) in named.iter().enumerate() {
            if roles.contains_key(&role.id) {
                self.wrong(
                    &format!("workflow/role/{index}/id"),
                    format!("there is already a role `{}`", role.id),
                    "remove this one, or give it another id",
                );
            } else {
                roles.insert(role.id.clone(), role.includes.iter().cloned().collect());
            }
        }
        for (index, role) in named.iter().enumerate() {
            for (at, included) in role.includes.iter().enumerate() {
                self.role(
                    &format!("workflow/role/{index}/includes/{at}"),
                    included,
                    &roles,
                );
            }
        }
        roles
    }

    /// The workflow `section` describes, at `path`, starting from `base` or,
    /// without one, from its preset.
    fn draft(
        &mut self,
        path: &str,
        base: Option<&Draft>,
        section: file::Workflow,
        roles: &Roles,
    ) -> Draft {
        let mut draft = base.cloned().unwrap_or_else(|| {
            let own = !section.state.is_empty();
            let preset = section.preset.or((!own).then_some(Preset::Standard));
            let at = match section.preset {
                Some(_) => format!("{path}/preset"),
                None => path.to_owned(),
            };
            let mut states = vec![State::new(State::MISSING), State::new(State::OUTDATED)];
            states.extend(preset.map(Preset::states).unwrap_or_default());
            Draft {
                start: path.to_owned(),
                states: states
                    .into_iter()
                    .map(|state| (state, at.clone()))
                    .collect(),
                transitions: preset.map(Preset::transitions).unwrap_or_default(),
                machine: preset.map(|preset| (preset.machine(), at.clone())),
                source_changed: (State::new(State::OUTDATED), at),
                untracked: None,
                unknown_author: preset.map(Preset::unknown_author).unwrap_or_default(),
                open_to: OpenTo::default(),
                ship: BTreeMap::new(),
            }
        });
        for (index, file::NamedState { id }) in section.state.into_iter().enumerate() {
            let at = format!("{path}/state/{index}/id");
            if id.as_str().is_empty() {
                self.wrong(&at, "the state has no name", "give it one");
            } else if draft.states.iter().any(|(state, _)| *state == id) {
                self.wrong(
                    &at,
                    format!("there is already a state `{id}`"),
                    "remove this one, or give it another id",
                );
            } else {
                draft.states.push((id, at));
            }
        }
        let states: Vec<State> = draft
            .states
            .iter()
            .map(|(state, _)| state.clone())
            .collect();
        for (index, transition) in section.transition.into_iter().enumerate() {
            let at = format!("{path}/transition/{index}");
            for (key, state) in [("from", &transition.from), ("to", &transition.to)] {
                self.state(&format!("{at}/{key}"), state, &states);
            }
            if transition.from == transition.to {
                self.wrong(
                    &format!("{at}/to"),
                    format!("the transition leads from `{}` to itself", transition.to),
                    "write another state in `to`, or remove the transition",
                );
            }
            if let Some(role) = &transition.role {
                self.role(&format!("{at}/role"), role, roles);
            }
            draft
                .transitions
                .retain(|other| (&other.from, &other.to) != (&transition.from, &transition.to));
            draft.transitions.push(transition);
        }
        for (environment, shipped) in section.ship {
            for (index, state) in shipped.iter().enumerate() {
                self.state(
                    &format!("{path}/ship/{environment}/{index}"),
                    state,
                    &states,
                );
            }
            draft.ship.insert(environment, shipped);
        }
        if let Some(machine) = section.machine {
            let at = format!("{path}/machine");
            self.state(&at, &machine, &states);
            draft.machine = Some((machine, at));
        }
        if let Some(changed) = section.source_changed {
            let at = format!("{path}/source_changed");
            self.state(&at, &changed, &states);
            draft.source_changed = (changed, at);
        }
        if let Some(untracked) = section.untracked {
            let at = format!("{path}/untracked");
            self.state(&at, &untracked, &states);
            draft.untracked = Some((untracked, at));
        }
        if let Some(unknown) = section.unknown_author {
            draft.unknown_author = unknown;
        }
        if let Some(open_to) = section.open_to {
            draft.open_to = open_to;
        }
        draft
    }

    /// The workflow `draft` is, once it is checked that every state can be
    /// reached, that a translation can leave the states Reef puts it in, and
    /// that an engine's translation can land where it is meant to.
    fn whole(&mut self, draft: Draft, roles: &Roles) -> Workflow {
        let Draft {
            start,
            states,
            transitions,
            machine,
            source_changed: (changed, changed_at),
            untracked,
            unknown_author,
            open_to,
            ship,
        } = draft;
        // Every workflow has `missing` and `outdated`, so there is a last.
        let kept = untracked.as_ref().or(machine.as_ref()).or(states.last());
        let workflow = Workflow {
            states: states.iter().map(|(state, _)| state.clone()).collect(),
            transitions,
            roles: roles.clone(),
            machine: machine.as_ref().map(|(state, _)| state.clone()),
            source_changed: changed.clone(),
            untracked: kept.map_or(changed.clone(), |(state, _)| state.clone()),
            ship,
            unknown_author,
            open_to,
        };
        let known = |state: &State| workflow.states.contains(state);
        let leaves = |state: &State| workflow.transitions.iter().any(|way| &way.from == state);
        let missing = State::new(State::MISSING);
        if !leaves(&missing) {
            self.left(&start, &missing);
        }
        if changed == missing {
            self.wrong(
                &changed_at,
                "a translation whose source changed is not missing",
                "write `outdated`, or another state it waits in",
            );
        } else if known(&changed) && !leaves(&changed) {
            self.left(&changed_at, &changed);
        }
        let mut reached = workflow.reachable(&missing);
        reached.extend(workflow.reachable(&changed));
        for (state, at) in &states {
            let kept = [State::MISSING, State::OUTDATED].contains(&state.as_str());
            if !kept && !reached.contains(state) {
                self.wrong(
                    at,
                    format!("nothing leads to the state `{state}`"),
                    format!(
                        "add a `[[workflow.transition]]` with `to = \"{state}\"`, or remove the state"
                    ),
                );
            }
        }
        if let Some((untracked, at)) = untracked
            && untracked == missing
        {
            self.wrong(
                &at,
                "a translation that is in its catalog is not missing",
                "write the state it waits in, such as `machine`",
            );
        }
        if let Some((machine, at)) = machine {
            let open = workflow.transition(&missing, &machine);
            if machine == missing {
                self.wrong(
                    &at,
                    "an engine's translation is not missing",
                    "write the state it waits in, such as `machine`",
                );
            } else if known(&machine) && open.is_none_or(|way| way.role.is_some()) {
                self.wrong(
                    &at,
                    format!("no engine can put a translation in `{machine}`"),
                    format!(
                        "add a `[[workflow.transition]]` from `missing` to `{machine}` without a `role`, \
                         or write a state one leads to"
                    ),
                );
            }
        }
        workflow
    }

    /// Adds that nothing leads on from `state`, at `path`.
    fn left(&mut self, path: &str, state: &State) {
        self.wrong(
            path,
            format!("nothing leads on from `{state}`"),
            format!("add a `[[workflow.transition]]` with `from = \"{state}\"`"),
        );
    }

    /// Adds every role the project names that lets no one make any
    /// transition, in any locale.
    fn granted(&mut self, named: &[file::NamedRole], workflows: &PerLocale<Workflow>) {
        let all = || workflows.locales.values().chain([&workflows.default]);
        let needed: BTreeSet<&Role> = all()
            .flat_map(|workflow| &workflow.transitions)
            .filter_map(|way| way.role.as_ref())
            .collect();
        for (index, role) in named.iter().enumerate() {
            let held = |needed: &&Role| workflows.default.holds(&role.id, needed);
            if !needed.iter().any(held) {
                self.wrong(
                    &format!("workflow/role/{index}/id"),
                    format!("the role `{}` lets no one make a transition", role.id),
                    "name it, or a role it includes, as the `role` of a `[[workflow.transition]]`, \
                     or remove it",
                );
            }
        }
    }

    fn state(&mut self, path: &str, state: &State, states: &[State]) {
        if !states.contains(state) {
            self.wrong(
                path,
                format!("there is no state `{state}`"),
                format!(
                    "write one of {}, or add a `[[workflow.state]]`",
                    listed(states)
                ),
            );
        }
    }

    pub(super) fn role(&mut self, path: &str, role: &Role, roles: &Roles) {
        if !roles.contains_key(role) {
            self.wrong(
                path,
                format!("there is no role `{role}`"),
                format!(
                    "write one of {}, or add a `[[workflow.role]]`",
                    listed(roles.keys())
                ),
            );
        }
    }
}

/// `names` in backticks, with commas between them.
fn listed<T: std::fmt::Display>(names: impl IntoIterator<Item = T>) -> String {
    let names: Vec<String> = names.into_iter().map(|name| format!("`{name}`")).collect();
    names.join(", ")
}
