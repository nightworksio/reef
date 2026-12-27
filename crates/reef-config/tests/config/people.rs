//! `[editor.people]`: who may sign in, and the roles they hold.

use reef_config::{Member, SessionDays, SignIn};
use reef_model::Role;

use crate::errors::refused;
use crate::{LEAST, locale};

const BY_MAIL: &str = "[editor]\nauth = [\"magic-link\"]\n";

fn roles(named: &[&str]) -> Vec<Role> {
    named.iter().map(|role| Role::new(*role)).collect()
}

#[test]
fn a_person_has_an_address_and_roles_everywhere_and_in_one_language() {
    let text = format!(
        "{LEAST}{BY_MAIL}[editor.people.ada]\nemail = \"Ada@Example.test\"\nroles = [\"translator\"]\n\
         locales = {{ nl = [\"reviewer\"] }}\n[editor.people.b-2]\nemail = \"b@example.test\"\n"
    );
    let config = reef_config::read("reef.toml", &text).unwrap();
    let ada = Member {
        email: "ada@example.test".to_owned(),
        roles: roles(&["translator"]),
        locales: [(locale("nl"), roles(&["reviewer"]))].into(),
    };
    let other = Member {
        email: "b@example.test".to_owned(),
        roles: Vec::new(),
        locales: [].into(),
    };
    let expected = [("ada".to_owned(), ada), ("b-2".to_owned(), other)];
    assert_eq!(config.people, expected.into());
}

#[test]
fn a_session_lasts_a_week_unused_and_a_month_unless_it_is_set() {
    let read = |more: &str| {
        let text = format!("{LEAST}[editor]\n{more}");
        reef_config::read("reef.toml", &text).unwrap().session
    };
    assert_eq!(read(""), SessionDays { idle: 7, most: 30 });
    let set = read("idle_days = 1\nsession_days = 365\n");
    assert_eq!(set, SessionDays { idle: 1, most: 365 });
    refused(
        "[editor]\nidle_days = 0\nsession_days = 366\n",
        "reef.toml:8:1: a session does not last 0 days; write a number from 1 to 365\n\
         reef.toml:9:1: a session does not last 366 days; write a number from 1 to 365",
    );
}

#[test]
fn nobody_is_named_where_nobody_signs_in_by_email() {
    refused(
        "[editor.people.ada]\nemail = \"ada@example.test\"\n",
        "reef.toml:7:9: nobody signs in by email, so nobody here can sign in; add `\"magic-link\"` to `auth` in `[editor]`, or remove `people`",
    );
}

#[test]
fn an_id_is_simple_and_none_reef_gives() {
    let longest = "a".repeat(64);
    let text = format!("{LEAST}{BY_MAIL}[editor.people.{longest}]\nemail = \"a@b\"\n");
    assert!(reef_config::read("reef.toml", &text).is_ok());
    let long = "a".repeat(65);
    for id in ["Ada", "a_b", "\"\"", "\"a b\"", &long] {
        let named = id.trim_matches('"');
        refused(
            &format!("{BY_MAIL}[editor.people.{id}]\nemail = \"a@b\"\n"),
            &format!(
                "reef.toml:9:16: `{named}` is no id of a person; write up to 64 lower-case letters, digits and `-`, such as `ada`"
            ),
        );
    }
    for id in ["local", "invite-ada"] {
        refused(
            &format!("{BY_MAIL}[editor.people.{id}]\nemail = \"a@b\"\n"),
            &format!(
                "reef.toml:9:16: `{id}` is an id Reef gives itself; write another, such as `ada`"
            ),
        );
    }
}

#[test]
fn an_address_is_one_and_one_person_s() {
    for email in [
        "", "ada", "@b", "a@", "a@b@c", "a b@c", "a@b,c@d", "<a@b>", "a@b;c", "a@\u{7}b",
    ] {
        let written = email.replace('\u{7}', "\\u0007");
        refused(
            &format!("{BY_MAIL}[editor.people.ada]\nemail = \"{written}\"\n"),
            &format!(
                "reef.toml:10:1: `{email}` is no email address; write one, such as `ada@example.com`"
            ),
        );
    }
    refused(
        &format!(
            "{BY_MAIL}[editor.people.ada]\nemail = \"a@b\"\n[editor.people.bo]\nemail = \"A@B\"\n"
        ),
        "reef.toml:12:1: `A@B` is the address of `ada` too; give each person an address of their own",
    );
}

#[test]
fn a_role_is_the_workflow_s_and_a_language_the_project_s() {
    refused(
        &format!(
            "{BY_MAIL}[editor.people.ada]\nemail = \"a@b\"\nroles = [\"boss\"]\n\
             [editor.people.ada.locales]\nnl = [\"translator\", \"chief\"]\nfr = []\n"
        ),
        "reef.toml:11:10: there is no role `boss`; write one of `admin`, `reviewer`, `translator`, or add a `[[workflow.role]]`\n\
         reef.toml:13:21: there is no role `chief`; write one of `admin`, `reviewer`, `translator`, or add a `[[workflow.role]]`\n\
         reef.toml:14:1: the project has no locale `fr`; add it to `locales` in `[project]`, or remove it here",
    );
}

#[test]
fn each_way_to_sign_in_goes_by_the_name_it_is_written_with() {
    for (way, name) in [
        (SignIn::MagicLink, "magic-link"),
        (SignIn::Invite, "invite"),
        (SignIn::Github, "github"),
        (SignIn::Gitlab, "gitlab"),
        (SignIn::Forgejo, "forgejo"),
        (SignIn::Oidc, "oidc"),
    ] {
        assert_eq!(way.name(), name);
        let text = format!("{LEAST}[editor]\nauth = [\"{name}\"]\n");
        let config = reef_config::read("reef.toml", &text).unwrap();
        assert_eq!(config.auth, [way]);
    }
}
