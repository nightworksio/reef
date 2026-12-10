//! The workflow a project writes: what it adds to a preset, what each locale
//! changes, and the mistakes that would leave a translation stuck.

use reef_model::{Role, State};

use crate::errors::refused;
use crate::{LEAST, config, locale};

fn states(names: &[&str]) -> Vec<State> {
    names.iter().copied().map(State::new).collect()
}

#[test]
fn a_transition_that_goes_nowhere_or_needs_a_role_no_one_has() {
    refused(
        "[[workflow.transition]]\nfrom = \"reviewed\"\nto = \"reviewed\"\nrole = \"legal\"\n",
        "reef.toml:9:1: the transition leads from `reviewed` to itself; \
         write another state in `to`, or remove the transition\n\
         reef.toml:10:1: there is no role `legal`; \
         write one of `admin`, `reviewer`, `translator`, or add a `[[workflow.role]]`",
    );
}

#[test]
fn a_role_that_is_there_twice_includes_nothing_or_is_never_needed() {
    refused(
        "[[workflow.role]]\nid = \"reviewer\"\n\
         [[workflow.role]]\nid = \"legal\"\nincludes = [\"counsel\"]\n\
         [[workflow.role]]\nid = \"idle\"\n",
        "reef.toml:8:1: there is already a role `reviewer`; remove this one, or give it another id\n\
         reef.toml:10:1: the role `legal` lets no one make a transition; name it, or a role it \
         includes, as the `role` of a `[[workflow.transition]]`, or remove it\n\
         reef.toml:11:13: there is no role `counsel`; write one of `admin`, `idle`, `legal`, \
         `reviewer`, `translator`, or add a `[[workflow.role]]`\n\
         reef.toml:13:1: the role `idle` lets no one make a transition; name it, or a role it \
         includes, as the `role` of a `[[workflow.transition]]`, or remove it",
    );
}

#[test]
fn a_state_no_transition_leaves_reaches_only_itself() {
    let workflow = config(LEAST).workflow.default;
    let nowhere = State::new("nowhere");
    assert_eq!(workflow.reachable(&nowhere), [nowhere].into());
}

#[test]
fn a_role_may_do_what_the_roles_it_includes_may() {
    let text = format!(
        "{LEAST}[[workflow.role]]\nid = \"legal\"\nincludes = [\"reviewer\"]\n\
         [[workflow.transition]]\nfrom = \"approved\"\nto = \"reviewed\"\nrole = \"legal\"\n"
    );
    let workflow = config(&text).workflow.default;
    let role = Role::new;
    assert!(workflow.holds(&role("legal"), &role(Role::TRANSLATOR)));
    assert!(workflow.holds(&role(Role::ADMIN), &role(Role::TRANSLATOR)));
    assert!(!workflow.holds(&role(Role::TRANSLATOR), &role(Role::REVIEWER)));
    assert!(!workflow.holds(&role("nobody"), &role(Role::TRANSLATOR)));
    let way = workflow.transition(&State::new("approved"), &State::new("reviewed"));
    assert_eq!(way.and_then(|way| way.role.clone()), Some(role("legal")));
    assert_eq!(
        workflow.transition(&State::new("approved"), &State::new("machine")),
        None
    );
}

#[test]
fn a_state_nothing_leads_to_and_settings_that_strand_a_translation() {
    refused(
        "[workflow]\npreset = \"standard\"\nmachine = \"reviewed\"\nsource_changed = \"missing\"\n\
         [[workflow.state]]\nid = \"legal\"\n",
        "reef.toml:9:1: no engine can put a translation in `reviewed`; add a \
         `[[workflow.transition]]` from `missing` to `reviewed` without a `role`, or write a \
         state one leads to\n\
         reef.toml:10:1: a translation whose source changed is not missing; write `outdated`, \
         or another state it waits in\n\
         reef.toml:12:1: nothing leads to the state `legal`; add a `[[workflow.transition]]` \
         with `to = \"legal\"`, or remove the state",
    );
    refused(
        "[workflow]\nsource_changed = \"approved\"\n",
        "reef.toml:8:1: nothing leads on from `approved`; add a `[[workflow.transition]]` \
         with `from = \"approved\"`",
    );
}

#[test]
fn a_setting_names_a_state_that_is_not_there() {
    let known = "write one of `missing`, `outdated`, `machine`, `reviewed`, `approved`, \
                 or add a `[[workflow.state]]`";
    for key in ["machine", "source_changed"] {
        refused(
            &format!("[workflow]\n{key} = \"gone\"\n"),
            &format!("reef.toml:8:1: there is no state `gone`; {known}"),
        );
    }
    refused(
        "[workflow]\nmachine = \"missing\"\n",
        "reef.toml:8:1: an engine's translation is not missing; \
         write the state it waits in, such as `machine`",
    );
}

#[test]
fn each_preset_says_where_a_translation_lands() {
    let workflow = |preset: &str| {
        config(&format!("{LEAST}[workflow]\npreset = \"{preset}\"\n"))
            .workflow
            .default
    };
    assert_eq!(workflow("simple").machine, Some(State::new("done")));
    for preset in ["standard", "strict"] {
        let workflow = workflow(preset);
        assert_eq!(workflow.machine, Some(State::new("machine")), "{preset}");
        assert_eq!(workflow.source_changed, State::new("outdated"), "{preset}");
    }
    let own = "[[workflow.state]]\nid = \"done\"\n\
               [[workflow.transition]]\nfrom = \"missing\"\nto = \"done\"\n\
               [[workflow.transition]]\nfrom = \"outdated\"\nto = \"done\"\n";
    assert_eq!(
        config(&format!("{LEAST}{own}")).workflow.default.machine,
        None
    );
    let set = format!("{LEAST}{own}[workflow]\nmachine = \"done\"\n");
    assert_eq!(
        config(&set).workflow.default.machine,
        Some(State::new("done"))
    );
}

#[test]
fn a_locale_adds_to_the_projects_workflow_or_starts_from_its_own_preset() {
    let text = format!(
        "{LEAST}[workflow.ship]\nproduction = [\"approved\"]\nstaging = [\"machine\", \"approved\"]\n\
         [workflow.locale.nl]\npreset = \"simple\"\nship = {{ production = [\"done\"] }}\n\
         [workflow.locale.de]\nsource_changed = \"machine\"\nship = {{ production = [\"legal\"] }}\n\
         [[workflow.locale.de.state]]\nid = \"legal\"\n\
         [[workflow.locale.de.transition]]\nfrom = \"approved\"\nto = \"legal\"\nrole = \"admin\"\n"
    );
    let workflows = config(&text).workflow;
    let project = &workflows.default;
    assert_eq!(
        project.states,
        states(&["missing", "outdated", "machine", "reviewed", "approved"])
    );
    let nl = workflows.get(&locale("nl"));
    assert_eq!(nl.states, states(&["missing", "outdated", "done"]));
    assert_eq!(nl.machine, Some(State::new("done")));
    assert_eq!(nl.ship.len(), 1);
    assert_eq!(nl.ship["production"], states(&["done"]));
    let de = workflows.get(&locale("de"));
    assert_eq!(de.states.last(), Some(&State::new("legal")));
    assert_eq!(de.transitions.len(), project.transitions.len() + 1);
    assert_eq!(de.source_changed, State::new("machine"));
    assert_eq!(de.ship["production"], states(&["legal"]));
    assert_eq!(de.ship["staging"], project.ship["staging"]);
    assert_eq!(de.roles, project.roles);
}

#[test]
fn a_locale_has_no_roles_or_locales_of_its_own() {
    refused(
        "[workflow.locale.fr]\npreset = \"simple\"\n\
         [[workflow.locale.nl.role]]\nid = \"legal\"\n\
         [workflow.locale.nl.locale.de]\npreset = \"simple\"\n",
        "reef.toml:7:18: the project has no locale `fr`; \
         add it to `locales` in `[project]`, or remove it here\n\
         reef.toml:9:22: a locale has no roles of its own; \
         move them to the project's `[[workflow.role]]`\n\
         reef.toml:11:21: a locale has no locales of its own; move them to `[workflow.locale]`",
    );
}

#[test]
fn a_mistake_a_locale_takes_over_from_the_project_is_named_once() {
    refused(
        "[[workflow.state]]\nid = \"legal\"\n[workflow.locale.nl]\nmachine = \"machine\"\n",
        "reef.toml:7:3: nothing leads on from `missing`; add a `[[workflow.transition]]` with `from = \"missing\"`\n\
         reef.toml:7:3: nothing leads on from `outdated`; add a `[[workflow.transition]]` with `from = \"outdated\"`\n\
         reef.toml:8:1: nothing leads to the state `legal`; add a `[[workflow.transition]]` \
         with `to = \"legal\"`, or remove the state\n\
         reef.toml:10:1: there is no state `machine`; write one of `missing`, `outdated`, `legal`, \
         or add a `[[workflow.state]]`",
    );
}
