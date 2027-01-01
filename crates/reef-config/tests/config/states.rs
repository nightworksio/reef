//! Where the record of each translation's state is kept, and who is believed
//! about it.

use reef_config::{Authority, OpenTo, UnknownAuthor};
use reef_model::{FormatId, Role, State};

use crate::errors::refused;
use crate::{LEAST, config, locale};

#[test]
fn the_record_is_in_reef_state_and_a_format_with_states_is_believed_first() {
    let states = config(LEAST).states;
    assert_eq!(states.dir, ".reef/state");
    let authority = |format| states.authority(format);
    assert_eq!(authority(FormatId::Po), Authority::Both);
    assert_eq!(authority(FormatId::Xliff), Authority::Both);
    // It says which source a translation is of, so it knows what is outdated.
    assert_eq!(authority(FormatId::Lunarlight), Authority::File);
    assert_eq!(authority(FormatId::LaravelPhp), Authority::Sidecar);
    assert_eq!(authority(FormatId::Xcstrings), Authority::Sidecar);
}

#[test]
fn a_project_says_where_the_record_is_and_who_is_believed() {
    let text = format!(
        "{LEAST}[state]\ndir = \"i18n/state\"\n\
         [state.authority]\npo = \"file\"\nxliff = \"sidecar\"\nlaravel-php = \"sidecar\"\n"
    );
    let states = config(&text).states;
    assert_eq!(states.dir, "i18n/state");
    assert_eq!(states.authority(FormatId::Po), Authority::File);
    assert_eq!(states.authority(FormatId::Xliff), Authority::Sidecar);
    assert_eq!(states.authority(FormatId::LaravelPhp), Authority::Sidecar);
}

#[test]
fn every_authority_has_the_name_it_is_set_by() {
    let names = [Authority::File, Authority::Sidecar, Authority::Both].map(Authority::name);
    assert_eq!(names, ["file", "sidecar", "both"]);
}

#[test]
fn a_format_that_writes_no_state_is_held_by_the_sidecar() {
    refused(
        "[state.authority]\nlaravel-php = \"file\"\nandroid = \"both\"\n",
        "reef.toml:8:1: `laravel-php` files write no state, so the sidecar holds it; \
         remove `laravel-php`, or write `\"sidecar\"`\n\
         reef.toml:9:1: `android` files write no state, so the sidecar holds it; \
         remove `android`, or write `\"sidecar\"`",
    );
}

#[test]
fn the_record_stays_in_the_project() {
    refused(
        "[state]\ndir = \"\"\n",
        "reef.toml:8:1: the sidecars have no directory; write one, such as `.reef/state`",
    );
    for dir in ["/var/state", "../state"] {
        refused(
            &format!("[state]\ndir = \"{dir}\"\n"),
            "reef.toml:8:1: the path leads out of the project; \
             write it from the directory `reef.toml` is in",
        );
    }
}

#[test]
fn an_untracked_translation_waits_for_review_unless_the_workflow_says() {
    let untracked = |more: &str| config(&format!("{LEAST}{more}")).workflow;
    let workflow = untracked("");
    assert_eq!(workflow.default.untracked, State::new("machine"));
    let simple = untracked("[workflow]\npreset = \"simple\"\n");
    assert_eq!(simple.default.untracked, State::new("done"));
    let set = untracked(
        "[workflow]\nuntracked = \"approved\"\n\
         [workflow.locale.nl]\nuntracked = \"reviewed\"\n",
    );
    assert_eq!(set.default.untracked, State::new("approved"));
    assert_eq!(set.get(&locale("nl")).untracked, State::new("reviewed"));
    assert_eq!(set.get(&locale("de")).untracked, State::new("approved"));
    let own = untracked(
        "[[workflow.state]]\nid = \"seen\"\n[[workflow.state]]\nid = \"legal\"\n\
         [[workflow.transition]]\nfrom = \"missing\"\nto = \"seen\"\nrole = \"admin\"\n\
         [[workflow.transition]]\nfrom = \"outdated\"\nto = \"seen\"\nrole = \"admin\"\n\
         [[workflow.transition]]\nfrom = \"seen\"\nto = \"legal\"\nrole = \"admin\"\n",
    );
    assert_eq!(own.default.untracked, State::new("legal"));
}

#[test]
fn an_untracked_translation_is_in_a_state_that_is_there_and_not_missing() {
    refused(
        "[workflow]\nuntracked = \"missing\"\n",
        "reef.toml:8:1: a translation that is in its catalog is not missing; \
         write the state it waits in, such as `machine`",
    );
    refused(
        "[workflow]\nuntracked = \"seen\"\n",
        "reef.toml:8:1: there is no state `seen`; write one of `missing`, `outdated`, \
         `machine`, `reviewed`, `approved`, or add a `[[workflow.state]]`",
    );
}

#[test]
fn a_path_with_a_backslash_is_told_to_have_slashes() {
    refused(
        "[[catalog]]\nformat = \"i18next\"\npath = 'lang\\{locale}\\a.json'\n\
         [state]\ndir = 'i18n\\state'\n",
        "reef.toml:9:1: the path has a `\\` in it, which not every system reads alike; \
         write `/` between its parts\n\
         reef.toml:11:1: the path has a `\\` in it, which not every system reads alike; \
         write `/` between its parts",
    );
    refused(
        "[state]\ndir = \"C:/state\"\n",
        "reef.toml:8:1: the path leads out of the project; \
         write it from the directory `reef.toml` is in",
    );
}

#[test]
fn a_state_has_a_name() {
    refused(
        "[workflow]\npreset = \"standard\"\n[[workflow.state]]\nid = \"\"\n",
        "reef.toml:10:1: the state has no name; give it one",
    );
}

#[test]
fn an_author_reef_cannot_name_is_nobody_unless_the_workflow_is_strict() {
    let workflow = |more: &str| config(&format!("{LEAST}{more}")).workflow;
    assert_eq!(workflow("").default.unknown_author, UnknownAuthor::Nobody);
    let simple = workflow("[workflow]\npreset = \"simple\"\n");
    assert_eq!(simple.default.unknown_author, UnknownAuthor::Nobody);
    let strict = workflow("[workflow]\npreset = \"strict\"\n");
    assert_eq!(strict.default.unknown_author, UnknownAuthor::Anyone);
    let set = workflow(
        "[workflow]\nunknown_author = \"anyone\"\n\
         [workflow.locale.nl]\nunknown_author = \"nobody\"\n\
         [workflow.locale.de]\npreset = \"standard\"\n",
    );
    assert_eq!(set.default.unknown_author, UnknownAuthor::Anyone);
    assert_eq!(set.get(&locale("nl")).unknown_author, UnknownAuthor::Nobody);
    // A locale that names a preset starts from it.
    assert_eq!(set.get(&locale("de")).unknown_author, UnknownAuthor::Nobody);
    assert_eq!(set.get(&locale("fr")).unknown_author, UnknownAuthor::Anyone);
    refused(
        "[workflow]\nunknown_author = \"someone\"\n",
        "reef.toml:8:18: unknown variant `someone`; write `nobody` or `anyone`",
    );
}

#[test]
fn a_transition_without_a_role_is_open_to_translators_unless_the_project_says_anyone() {
    let workflow = |more: &str| config(&format!("{LEAST}{more}")).workflow;
    for preset in ["simple", "standard", "strict"] {
        let preset = workflow(&format!("[workflow]\npreset = \"{preset}\"\n"));
        assert_eq!(preset.default.open_to, OpenTo::Translators);
    }
    let set = workflow(
        "[workflow]\nopen_to = \"anyone\"\n\
         [workflow.locale.nl]\nopen_to = \"translators\"\n",
    );
    assert_eq!(set.default.open_to, OpenTo::Anyone);
    assert_eq!(set.get(&locale("nl")).open_to, OpenTo::Translators);
    assert_eq!(set.get(&locale("fr")).open_to, OpenTo::Anyone);
    // The role a move asks of a person: its own, or as it is open.
    let needs = |open: bool, from: &str, to: &str| {
        let tag = if open { "fr" } else { "nl" };
        let workflow = set.get(&locale(tag));
        let way = workflow.transition(&State::new(from), &State::new(to));
        workflow.needs(way.unwrap())
    };
    let translator = Some(Role::new(Role::TRANSLATOR));
    assert_eq!(needs(false, "missing", "machine"), translator);
    assert_eq!(needs(true, "missing", "machine"), None);
    for open in [false, true] {
        let reviewer = Some(Role::new(Role::REVIEWER));
        assert_eq!(needs(open, "machine", "reviewed"), reviewer);
    }
    refused(
        "[workflow]\nopen_to = \"everyone\"\n",
        "reef.toml:8:11: unknown variant `everyone`; write `translators` or `anyone`",
    );
}
