use std::collections::BTreeMap;

use super::*;
use crate::api::Language;
use crate::draft::tests::text;

fn found(severity: &str) -> Found {
    Found {
        severity: severity.to_owned(),
        when: String::new(),
        what: String::new(),
    }
}

#[test]
fn a_state_is_said_in_words_and_looks_as_far_as_it_is() {
    assert_eq!(state("source_changed"), "source changed");
    assert_eq!(state("signed-off"), "signed off");
    let states = ["missing", "machine", "approved"].map(str::to_owned);
    let tones = ["conflict", "missing", "machine", "approved"].map(|one| tone(one, &states));
    assert_eq!(tones, ["apart", "todo", "way", "done"]);
}

#[test]
fn a_condition_is_said_in_words() {
    for (when, said) in [
        ("one", "One"),
        ("ordinal:few", "Order: few"),
        ("=0", "Exactly 0"),
        ("2..4", "2 to 4"),
        ("5..*", "5 and more"),
        ("*..3", "Up to 3"),
        ("device=mac&other", "device: mac, Other"),
        ("", "Translation"),
    ] {
        assert_eq!(label(when), said, "{when}");
    }
    assert_eq!(condition(""), "");
}

#[test]
fn what_the_checks_found_is_summed_up() {
    let (error, warn) = (found("error"), found("warn"));
    for (problems, said) in [
        (vec![], "The checks find nothing wrong."),
        (vec![error.clone()], "1 problem to put right."),
        (vec![warn.clone(), warn.clone()], "2 warnings."),
        (
            vec![error.clone(), warn, error],
            "2 problems to put right, 1 warning.",
        ),
    ] {
        assert_eq!(summed(&problems), said);
    }
}

#[test]
fn the_roles_of_somebody_are_said_where_they_hold_them() {
    let mut eve = Somebody {
        id: "Eve".to_owned(),
        roles: Vec::new(),
        locales: BTreeMap::new(),
        until: None,
    };
    assert_eq!(roles(&eve), ["no role: they read, and change nothing"]);
    eve.roles = vec!["reviewer".to_owned()];
    let own = vec!["translator".to_owned(), "admin".to_owned()];
    eve.locales.insert("nl".to_owned(), own);
    let said = ["reviewer in every language", "translator, admin in nl"];
    assert_eq!(roles(&eve), said);
}

#[test]
fn a_day_a_direction_and_the_first_text_are_said_as_they_are() {
    assert_eq!(day("2026-12-26T10:00:00Z"), "2026-12-26");
    assert_eq!(day("soon"), "soon");
    let project = Project {
        source: "en".to_owned(),
        direction: "ltr".to_owned(),
        locales: vec![Language {
            locale: "ar".to_owned(),
            direction: "rtl".to_owned(),
            states: Vec::new(),
        }],
    };
    assert_eq!(direction(Some(&project), "ar"), "rtl");
    assert_eq!(direction(Some(&project), "nl"), "ltr");
    assert_eq!(direction(None, "ar"), "ltr");
    assert_eq!(first(&[text("one", ""), text("other", "b")]), Some("b"));
    assert_eq!(first(&[]), None);
}
