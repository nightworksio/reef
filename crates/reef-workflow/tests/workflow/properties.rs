//! What holds of every workflow `reef.toml` can describe.

use std::collections::BTreeSet;
use std::fmt::Write;

use proptest::prelude::*;
use reef_config::Workflow;
use reef_model::{Role, State};
use reef_workflow::{Actor, By, Flow, Standing};

use crate::{LEAST, at, fingerprint, locale, person, text};

const PRESETS: [&str; 3] = ["simple", "standard", "strict"];

/// `missing`, `outdated`, then `s0`, `s1`… for a workflow of `own` states.
fn names(own: usize) -> Vec<String> {
    let mut names = vec![State::MISSING.to_owned(), State::OUTDATED.to_owned()];
    names.extend((0..own).map(|index| format!("s{index}")));
    names
}

/// A transition as it is generated: from, to, the role it needs, and
/// whether someone else makes it.
type Way = (usize, usize, Option<usize>, bool);

const ROLES: [&str; 3] = [Role::TRANSLATOR, Role::REVIEWER, Role::ADMIN];

/// A workflow of its own: `own` states, `ways` between them, and where an
/// engine's translation lands. With no state of its own, a project would
/// have the standard preset, so `own` is at least one.
fn written(own: usize, ways: &[Way], machine: Option<usize>) -> String {
    let names = names(own);
    let mut text = LEAST.to_owned();
    if let Some(machine) = machine {
        let _ = write!(text, "[workflow]\nmachine = \"{}\"\n", names[machine]);
    }
    for name in &names[2..] {
        let _ = write!(text, "[[workflow.state]]\nid = \"{name}\"\n");
    }
    for &(from, to, role, other) in ways {
        let _ = write!(
            text,
            "[[workflow.transition]]\nfrom = \"{}\"\nto = \"{}\"\nsomeone_else = {other}\n",
            names[from], names[to]
        );
        if let Some(role) = role {
            let _ = writeln!(text, "role = \"{}\"", ROLES[role]);
        }
    }
    text
}

/// Whether the workflow is one a translation cannot get stuck in, worked out
/// apart from the reader: by a fixed point over the transitions as written,
/// the later of two between the same states winning.
fn sound(own: usize, ways: &[Way], machine: Option<usize>) -> bool {
    let mut kept: Vec<Way> = Vec::new();
    for way in ways {
        kept.retain(|other| (other.0, other.1) != (way.0, way.1));
        kept.push(*way);
    }
    let mut reached = [0, 1].map(|root| reach(&kept, root, own));
    let all: Vec<bool> = (0..own + 2)
        .map(|state| reached.iter_mut().any(|from| from[state]))
        .collect();
    let leaves = |state| kept.iter().any(|way| way.0 == state);
    let lands = machine.is_none_or(|machine| {
        machine != 0
            && kept
                .iter()
                .any(|way| (way.0, way.1, way.2) == (0, machine, None))
    });
    ways.iter().all(|way| way.0 != way.1)
        && leaves(0)
        && leaves(1)
        && all[2..].iter().all(|reached| *reached)
        && lands
}

/// Which states `ways` lead to from `root`, by repeating one step until
/// nothing changes.
fn reach(ways: &[Way], root: usize, own: usize) -> Vec<bool> {
    let mut reached = vec![false; own + 2];
    reached[root] = true;
    loop {
        let before = reached.clone();
        for way in ways {
            if reached[way.0] {
                reached[way.1] = true;
            }
        }
        if reached == before {
            return reached;
        }
    }
}

/// A workflow of its own, as [`written`] writes it. Most have a spine, from
/// `missing` and `outdated` through every state, so that many are sound;
/// the other transitions never lead back to where they start, except one,
/// now and then, that does.
fn workflows() -> impl Strategy<Value = (usize, Vec<Way>, Option<usize>)> {
    (1..5_usize)
        .prop_flat_map(|own| {
            let count = own + 2;
            let way = (
                0..count,
                1..count,
                prop::option::of(0..ROLES.len()),
                any::<bool>(),
            );
            let others = prop::collection::vec(way, 0..8).prop_map(move |ways| {
                let to = |from, step| (from + step) % count;
                let ways = ways.into_iter();
                ways.map(|(from, step, role, other)| (from, to(from, step), role, other))
                    .collect::<Vec<Way>>()
            });
            (
                Just(own),
                prop::bool::weighted(0.8),
                others,
                prop::option::weighted(0.1, 0..count),
                prop::option::of(0..count),
            )
        })
        .prop_map(|(own, spine, others, looped, machine)| {
            let mut ways: Vec<Way> = Vec::new();
            if spine {
                ways.extend([(0, 2, None, false), (1, 2, None, false)]);
                ways.extend((2..=own).map(|state| (state, state + 1, Some(1), false)));
            }
            ways.extend(others);
            ways.extend(looped.map(|state| (state, state, None, false)));
            (own, ways, machine)
        })
}

/// Every state the people `ana` and `bo`, who hold every role, can move a
/// translation to from `missing`, taking turns where a move needs someone
/// else.
fn walked(workflow: &Workflow) -> BTreeSet<State> {
    let flow = Flow::new(workflow);
    let people = [
        person("ana", ROLES.as_slice()),
        person("bo", ROLES.as_slice()),
    ];
    let mut seen = BTreeSet::from([(State::new(State::MISSING), None::<By>)]);
    let mut next = vec![Standing::missing()];
    while let Some(standing) = next.pop() {
        for actor in &people {
            for to in flow.moves(&standing, actor) {
                if seen.insert((to.clone(), Some(actor.by()))) {
                    // What leaves `missing` is a text someone wrote in Reef.
                    next.push(Standing {
                        state: to.clone(),
                        by: Some(actor.by()),
                        text: Some(text()),
                        ..standing.clone()
                    });
                }
            }
        }
    }
    seen.into_iter().map(|(state, _)| state).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// The reader takes a workflow exactly when a translation cannot get
    /// stuck in it.
    #[test]
    fn the_reader_refuses_exactly_the_workflows_a_translation_gets_stuck_in(
        (own, ways, machine) in workflows()
    ) {
        let read = reef_config::read("reef.toml", &written(own, &ways, machine));
        prop_assert_eq!(read.is_ok(), sound(own, &ways, machine), "{:?}", read.err());
    }

    /// What can be reached is closed under the transitions, and is what the
    /// people of a project can reach by moving a translation one step at a
    /// time.
    #[test]
    fn the_reachable_states_are_the_transitions_closure(
        (own, ways, machine) in workflows()
    ) {
        let Ok(config) = reef_config::read("reef.toml", &written(own, &ways, machine)) else {
            return Ok(());
        };
        let workflow = &config.workflow.default;
        for state in &workflow.states {
            let reached = workflow.reachable(state);
            prop_assert!(reached.contains(state));
            for way in &workflow.transitions {
                prop_assert!(!reached.contains(&way.from) || reached.contains(&way.to));
            }
        }
        let missing = State::new(State::MISSING);
        prop_assert_eq!(walked(workflow), workflow.reachable(&missing));
    }

    /// An engine's translation lands in the one state that waits for it,
    /// whatever the translation stood at, or is refused.
    #[test]
    fn an_engine_never_lands_anywhere_else(
        (own, ways, machine) in workflows(),
        from in 0..7_usize,
    ) {
        let Ok(config) = reef_config::read("reef.toml", &written(own, &ways, machine)) else {
            return Ok(());
        };
        let workflow = &config.workflow.default;
        let flow = Flow::new(workflow);
        let state = workflow.states[from % workflow.states.len()].clone();
        let standing = Standing { state, ..Standing::missing() };
        if let Ok(proposed) = flow.propose(&standing, "deepl", (&fingerprint("a"), &text()), at(1)) {
            prop_assert_eq!(Some(&proposed.state), workflow.machine.as_ref());
        }
        let engine = Actor::Engine("deepl".to_owned());
        for to in flow.moves(&standing, &engine) {
            let way = workflow.transition(&standing.state, to);
            prop_assert!(way.is_some_and(|way| way.role.is_none()));
        }
    }

    /// A changed source moves every translation but a missing one to where
    /// the workflow says, once.
    #[test]
    fn a_changed_source_outdates_once(preset in 0..PRESETS.len(), from in 0..6_usize) {
        let text = format!("{LEAST}[workflow]\npreset = \"{}\"\n", PRESETS[preset]);
        let config = reef_config::read("reef.toml", &text).unwrap();
        let workflow = &config.workflow.default;
        let flow = Flow::new(workflow);
        let state = workflow.states[from % workflow.states.len()].clone();
        let (before, after) = (fingerprint("a"), fingerprint("b"));
        let standing = Standing {
            state: state.clone(),
            fingerprint: Some(before.clone()),
            ..Standing::missing()
        };
        prop_assert_eq!(flow.refresh(&standing, &before, at(1)), None);
        let moved = flow.refresh(&standing, &after, at(1));
        if state.as_str() == State::MISSING || state == workflow.source_changed {
            prop_assert_eq!(moved, None);
        } else {
            let moved = moved.unwrap();
            prop_assert_eq!(&moved.state, &workflow.source_changed);
            prop_assert_eq!(flow.refresh(&moved, &after, at(2)), None);
        }
    }

    /// Every preset, for the project and for any locale, is a workflow the
    /// reader takes, whose every state can be reached and whose engine's
    /// translations land where an open transition leads.
    #[test]
    fn every_preset_is_a_sound_workflow(
        project in 0..PRESETS.len(),
        nl in prop::option::of(0..PRESETS.len()),
    ) {
        let mut text = format!("{LEAST}[workflow]\npreset = \"{}\"\n", PRESETS[project]);
        if let Some(nl) = nl {
            let _ = write!(text, "[workflow.locale.nl]\npreset = \"{}\"\n", PRESETS[nl]);
        }
        let config = reef_config::read("reef.toml", &text).unwrap();
        let missing = State::new(State::MISSING);
        for tag in ["nl", "de"] {
            let workflow = config.workflow.get(&locale(tag));
            let mut reached = workflow.reachable(&missing);
            reached.extend(workflow.reachable(&workflow.source_changed));
            prop_assert_eq!(reached.len(), workflow.states.len());
            let machine = workflow.machine.as_ref().unwrap();
            let way = workflow.transition(&missing, machine).unwrap();
            prop_assert_eq!(&way.role, &None);
            prop_assert_eq!(walked(workflow), workflow.reachable(&missing));
        }
    }
}
