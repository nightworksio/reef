//! Documents, whose translation starts as a copy of its source: the copy is
//! no translation, neither before it is written nor in what is written of it.

use reef_checks::Said;
use reef_engines::project::{Edit, Wanted};
use reef_workflow::{Person, Roles};

use super::*;

const SIDECAR: &str = ".reef/state/de/docs/de/a.md.jsonl";
const GUIDE: &str = "# Guide\n\nRead this.\n\n```sh\nrun\n```\n\nThen API.\n";

fn documents() -> Config {
    read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"markdown\"\npath = \"docs/{{locale}}/**/*.md\"\n"
    ))
}

fn german() -> Asked {
    Asked {
        locales: vec![locale("de")],
        ..Asked::default()
    }
}

/// What a run into German comes to over `project`, with `answers` to what it
/// asks, and its files written.
fn ran(config: &Config, project: &FakeFiles, answers: &[&str]) -> Vec<String> {
    let (_, translated) = translate(config, project, &scripted(answers), &german());
    assert_eq!(now(project::apply(project, &translated.files)), []);
    came(&translated)
}

/// What a check finds translated into German in the first catalog.
fn there(config: &Config, project: &FakeFiles) -> Vec<String> {
    let paths = project.paths();
    let whole = project::Project {
        config,
        files: project,
        paths: &paths,
        code: None,
    };
    let gathered = now(project::gather(&whole, &german(), &clock())).unwrap();
    let entries = gathered.targets[0].catalog.entries.iter();
    entries.map(|entry| entry.key.to_string()).collect()
}

fn said(key: &str) -> String {
    format!("docs/de/a.md de {key}: machine by scripted, 0 warned")
}

#[test]
fn a_new_document_is_asked_for_in_full() {
    let config = documents();
    let project = files(&[("docs/en/a.md", GUIDE)]);
    assert_eq!(there(&config, &project), [""; 0]);
    // The last says what its source does, and is a translation as the others.
    let answers = ["Anleitung", "Lies das.", "Then API."];
    assert_eq!(
        ran(&config, &project, &answers),
        [said("1"), said("1.1"), said("1.2")]
    );
    let german = "# Anleitung\n\nLies das.\n\n```sh\nrun\n```\n\nThen API.\n";
    assert_eq!(text(&project, "docs/de/a.md").as_deref(), Some(german));
    assert_eq!(there(&config, &project), ["1", "1.1", "1.2"]);
    assert_eq!(ran(&config, &project, &[]), [""; 0]);
}

#[test]
fn what_is_left_of_a_new_document_is_no_translation_and_is_asked_for_again() {
    let config = documents();
    let project = files(&[("docs/en/a.md", GUIDE)]);
    let first = ran(&config, &project, &["Anleitung"]);
    assert_eq!(first[0], said("1"));
    assert!(!first[1].contains("machine"), "{first:?}");
    let partly = "# Anleitung\n\nRead this.\n\n```sh\nrun\n```\n\nThen API.\n";
    assert_eq!(text(&project, "docs/de/a.md").as_deref(), Some(partly));
    assert_eq!(there(&config, &project), ["1"]);
    let record = text(&project, SIDECAR).unwrap();
    let kept = Sidecar::parse(&record).unwrap().kept();
    let left = &kept.standings[&Key::new("1.1")];
    assert_eq!(
        (left.state.as_str(), &left.by, left.translated()),
        (State::MISSING, &Some(By::Reef), false)
    );

    // The source moves on, and the copy is still no translation of it.
    let moved = GUIDE.replace("Read this.", "Read that.");
    put(&project, "docs/en/a.md", moved.as_bytes());
    assert_eq!(there(&config, &project), ["1"]);

    // Somebody writes one by hand, which is theirs and is not asked for.
    let by_hand = partly.replace("Then API.", "Dann API.");
    put(&project, "docs/de/a.md", by_hand.as_bytes());
    assert_eq!(there(&config, &project), ["1", "1.2"]);
    assert_eq!(ran(&config, &project, &["Lies das."]), [said("1.1")]);
    let whole = by_hand.replace("Read this.", "Lies das.");
    assert_eq!(text(&project, "docs/de/a.md"), Some(whole));
    assert_eq!(there(&config, &project), ["1", "1.1", "1.2"]);
    // The record of the copy went with it: a key has one line.
    let record = text(&project, SIDECAR).unwrap();
    assert!(Sidecar::parse(&record).unwrap().kept().twice.is_empty());
    assert_eq!(ran(&config, &project, &[]), [""; 0]);
}

#[test]
fn a_document_reef_did_not_start_is_taken_as_it_is() {
    let config = documents();
    // Its last block says what its source does, and nothing says it is a copy.
    let german = "# Anleitung\n\nLies das.\n\n```sh\nrun\n```\n\nThen API.\n";
    let project = files(&[("docs/en/a.md", GUIDE), ("docs/de/a.md", german)]);
    assert_eq!(there(&config, &project), ["1", "1.1", "1.2"]);
    assert_eq!(ran(&config, &project, &[]), [""; 0]);
    assert_eq!(project.paths(), ["docs/de/a.md", "docs/en/a.md"]);
}

#[test]
fn a_new_email_is_asked_for_in_full() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"email\"\npath = \"mail/{{locale}}/*.txt\"\n"
    ));
    let project = files(&[("mail/en/hi.txt", "Subject: Hello\n\nRead this.\n")]);
    let translated = ran(&config, &project, &["Hallo", "Lies das."]);
    assert_eq!(translated.len(), 2, "{translated:?}");
    assert_eq!(
        text(&project, "mail/de/hi.txt").as_deref(),
        Some("Subject: Hallo\n\nLies das.\n")
    );
}

#[test]
fn a_person_writes_one_block_of_a_new_document() {
    let config = documents();
    let project = files(&[("docs/en/a.md", GUIDE)]);
    let person = Person {
        id: "ana".to_owned(),
        roles: Roles {
            everywhere: [reef_model::Role::new("admin")].into(),
            ..Roles::default()
        },
    };
    let edit = Edit {
        locale: locale("de"),
        path: "docs/de/a.md".to_owned(),
        key: Key::new("1.1"),
        seen: None,
        wanted: Wanted::Text {
            texts: vec![Said::new("", "Lies das.")],
            to: None,
        },
    };
    let paths = project.paths();
    let whole = project::Project {
        config: &config,
        files: &project,
        paths: &paths,
        code: None,
    };
    let made = now(project::edit(&whole, &person, &[edit], &clock())).unwrap();
    assert_eq!(now(project::apply(&project, &made.files)), []);
    assert_eq!(there(&config, &project), ["1.1"]);
    assert_eq!(
        ran(&config, &project, &["Anleitung", "Dann API."]),
        [said("1"), said("1.2")]
    );
}
