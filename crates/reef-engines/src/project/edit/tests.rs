use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use lunarlight_files::{Below, Files, Kept};
use lunarlight_testkit::{FakeClock, FakeFiles};
use reef_checks::Said;
use reef_config::{Check, Config, Severity};
use reef_model::{Entry, Fingerprint, Key, Locale, Message, Role, State, Syntax};
use reef_workflow::{Person, Refusal, Roles, Standing};

use super::{Edit, Edited, Edits, Refused, Wanted, edit, version};
use crate::project::{Project, apply};

const NOW: &str = "2026-12-24T10:00:00Z";

fn now<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(answer) => answer,
        Poll::Pending => panic!("a future of these tests answers at once"),
    }
}

fn locale(tag: &str) -> Locale {
    tag.parse().unwrap()
}

fn config(more: &str) -> Config {
    let text = format!(
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
         [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n{more}"
    );
    reef_config::read("reef.toml", &text).unwrap_or_else(|errors| panic!("{errors}"))
}

const ENGLISH: &str = "{\n    \"Hello\": \"Hello\",\n    \"Paid on :date\": \"Paid on :date\",\n    \"Bye\": \"Bye\"\n}\n";
const DUTCH: &str = "{\n    \"Hello\": \"Hallo\"\n}\n";
const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";

fn files(of: &[(&str, &str)]) -> FakeFiles {
    let files = FakeFiles::new();
    for (path, text) in of {
        let below = Below::new(path).unwrap();
        now(files.write(&below, text.as_bytes().to_vec(), Kept::SHARED)).unwrap();
    }
    files
}

fn text(files: &FakeFiles, path: &str) -> Option<String> {
    let bytes = now(files.read(&Below::new(path).unwrap(), 1 << 20)).unwrap();
    bytes.map(|bytes| String::from_utf8(bytes).unwrap())
}

fn person(roles: &[&str]) -> Person {
    Person {
        id: "ana".to_owned(),
        roles: Roles {
            everywhere: roles.iter().map(|role| Role::new(*role)).collect(),
            ..Roles::default()
        },
    }
}

fn written(key: &str, text: &str, to: Option<&str>) -> Edit {
    Edit {
        locale: locale("nl"),
        path: "lang/nl.json".to_owned(),
        key: Key::new(key),
        seen: None,
        wanted: Wanted::Text {
            texts: vec![Said::new("", text)],
            to: to.map(State::new),
        },
    }
}

fn wanted(key: &str, wanted: Wanted) -> Edit {
    Edit {
        wanted,
        ..written(key, "", None)
    }
}

/// What `edits` by `person` come to over `files`, and the files written.
fn edited(config: &Config, files: &FakeFiles, person: &Person, edits: &[Edit]) -> Edits {
    let paths = files.paths();
    let project = Project {
        config,
        files,
        paths: &paths,
        code: None,
    };
    let clock = FakeClock::at(NOW.parse().unwrap());
    let made = now(edit(&project, person, edits, &clock)).unwrap();
    let left = now(apply(files, &made.files));
    assert_eq!(left, Vec::new());
    made
}

fn paths(made: &Edits) -> Vec<&str> {
    made.files.iter().map(|file| file.path.as_str()).collect()
}

fn line(key: &str, state: &str, fingerprint: &str, by: &str) -> String {
    format!(
        "{{\"key\":\"{key}\",\"state\":\"{state}\",\"fingerprint\":\"{fingerprint}\",\"by\":\"{by}\",\"at\":\"{NOW}\"}}\n"
    )
}

fn entry(key: &str, text: &str) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message::new(Syntax::Plain, text),
        description: None,
        state: None,
        references: Vec::new(),
    }
}

fn fingerprint(source: &str) -> String {
    Fingerprint::of(&entry(source, source)).to_string()
}

#[test]
fn a_persons_translation_is_written_in_its_place_and_recorded_as_theirs() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let made = edited(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    assert_eq!(
        made.edits,
        [Edited::Written {
            state: State::new("reviewed"),
            warnings: Vec::new(),
        }]
    );
    assert_eq!(
        paths(&made),
        [".reef/memory/en-nl.jsonl", SIDECAR, "lang/nl.json"]
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Doei\"\n}\n"
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        line("Bye", "reviewed", &fingerprint("Bye"), "person:ana")
    );
    assert_eq!(
        text(&files, ".reef/memory/en-nl.jsonl").unwrap(),
        format!(
            "{{\"source\":\"Bye\",\"target\":\"Doei\",\"key\":\"Bye\",\"origin\":\"human:ana\",\
             \"state\":\"reviewed\",\"at\":\"{NOW}\"}}\n"
        )
    );
}

#[test]
fn a_translation_that_fails_the_checks_is_never_written() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let made = edited(
        &config,
        &files,
        &person(&["admin"]),
        &[written("Paid on :date", "Betaald op", None)],
    );
    let [Edited::Failed(problems)] = made.edits.as_slice() else {
        panic!("{:?}", made.edits);
    };
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].check, Check::Placeholders);
    assert_eq!(problems[0].severity, Severity::Error);
    assert_eq!(made.files, []);
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    assert_eq!(text(&files, SIDECAR), None);
}

#[test]
fn a_warning_is_said_and_the_translation_written() {
    let config = config("[checks]\nplaceholders = \"warn\"\n");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let made = edited(
        &config,
        &files,
        &person(&["admin"]),
        &[written("Paid on :date", "Betaald op", Some("reviewed"))],
    );
    let [Edited::Written { state, warnings }] = made.edits.as_slice() else {
        panic!("{:?}", made.edits);
    };
    assert_eq!(state.as_str(), "reviewed");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].check, Check::Placeholders);
}

#[test]
fn a_move_is_held_to_the_roles_and_writes_only_the_record() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let to = |state: &str| wanted("Hello", Wanted::Move(State::new(state)));
    // `Hello` was found without a record: `untracked`, which is `machine`.
    let made = edited(&config, &files, &person(&["translator"]), &[to("reviewed")]);
    assert_eq!(
        made.edits,
        [Edited::Refused(Refused::Moved(Refusal::Role {
            needed: Role::new("reviewer"),
        }))]
    );
    assert_eq!(made.files, []);
    let made = edited(&config, &files, &person(&["reviewer"]), &[to("reviewed")]);
    assert_eq!(
        made.edits,
        [Edited::Written {
            state: State::new("reviewed"),
            warnings: Vec::new(),
        }]
    );
    assert_eq!(paths(&made), [SIDECAR]);
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    let made = edited(&config, &files, &person(&["reviewer"]), &[to("missing")]);
    assert_eq!(
        made.edits,
        [Edited::Refused(Refused::Moved(Refusal::NoWay {
            from: State::new("reviewed"),
            to: State::new("missing"),
        }))]
    );
}

#[test]
fn what_is_not_translated_cannot_be_moved_or_outdated() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let edits = [
        wanted("Bye", Wanted::Move(State::new("reviewed"))),
        wanted("Bye", Wanted::Outdated),
    ];
    let made = edited(&config, &files, &person(&["admin"]), &edits);
    assert_eq!(
        made.edits,
        [
            Edited::Refused(Refused::Untranslated),
            Edited::Refused(Refused::Untranslated),
        ]
    );
    assert_eq!(
        Refused::Untranslated.to_string(),
        "it has no translation to move; write one, and move that"
    );
}

#[test]
fn a_reviewer_marks_a_translation_outdated_and_a_translator_may_not() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let edits = [wanted("Hello", Wanted::Outdated)];
    let made = edited(&config, &files, &person(&["translator"]), &edits);
    assert_eq!(
        made.edits,
        [Edited::Refused(Refused::Moved(Refusal::Role {
            needed: Role::new("reviewer"),
        }))]
    );
    let made = edited(&config, &files, &person(&["reviewer"]), &edits);
    assert_eq!(
        made.edits,
        [Edited::Written {
            state: State::new("outdated"),
            warnings: Vec::new(),
        }]
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        line("Hello", "outdated", &fingerprint("Hello"), "person:ana")
    );
}

#[test]
fn a_translation_written_again_stays_where_it_stands_where_they_could_have_put_it_there() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let to = |state: &str| wanted("Hello", Wanted::Move(State::new(state)));
    // Each edit of a call is held to what was read before any of them.
    let made = edited(
        &config,
        &files,
        &person(&["reviewer"]),
        &[to("reviewed"), to("approved")],
    );
    assert_eq!(
        made.edits[1],
        Edited::Refused(Refused::Moved(Refusal::NoWay {
            from: State::new("machine"),
            to: State::new("approved"),
        }))
    );
    let made = edited(&config, &files, &person(&["reviewer"]), &[to("approved")]);
    assert!(
        matches!(made.edits[0], Edited::Written { .. }),
        "{:?}",
        made.edits
    );
    let again = [written("Hello", "Hoi", None)];
    // Only a reviewer puts a translation in `approved`.
    let made = edited(&config, &files, &person(&["translator"]), &again);
    assert_eq!(
        made.edits,
        [Edited::Refused(Refused::Moved(Refusal::Role {
            needed: Role::new("reviewer"),
        }))]
    );
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    let made = edited(&config, &files, &person(&["reviewer"]), &again);
    assert_eq!(
        made.edits,
        [Edited::Written {
            state: State::new("approved"),
            warnings: Vec::new(),
        }]
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hoi\"\n}\n"
    );
    // Nothing leads into `missing`.
    let made = edited(
        &config,
        &files,
        &person(&["admin"]),
        &[written("Hello", "Hoi", Some("missing"))],
    );
    assert_eq!(
        made.edits,
        [Edited::Refused(Refused::Moved(Refusal::NoWay {
            from: State::new("approved"),
            to: State::new("missing"),
        }))]
    );
}

#[test]
fn an_edit_of_what_changed_since_it_was_seen_is_refused() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let hallo = entry("Hello", "Hallo");
    let machine = Standing {
        state: State::new("machine"),
        ..Standing::missing()
    };
    let seen = version(Some(&hallo), &machine);
    assert_eq!(seen, format!("{}:machine", Fingerprint::of(&hallo)));
    assert_eq!(version(None, &Standing::missing()), "-:missing");
    let at = |seen: &str| Edit {
        seen: Some(seen.to_owned()),
        ..written("Hello", "Hoi", None)
    };
    let made = edited(&config, &files, &person(&["admin"]), &[at("-:missing")]);
    assert_eq!(made.edits, [Edited::Refused(Refused::Stale)]);
    assert_eq!(
        Refused::Stale.to_string(),
        "it changed since it was read; read it again, and make the change to what it is now"
    );
    let made = edited(&config, &files, &person(&["admin"]), &[at(&seen)]);
    assert!(
        matches!(made.edits[0], Edited::Written { .. }),
        "{:?}",
        made.edits
    );
}

#[test]
fn an_edit_of_a_message_the_project_lacks_says_what_it_lacks() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let elsewhere = Edit {
        path: "lang/de.json".to_owned(),
        ..written("Hello", "Hallo", None)
    };
    let made = edited(
        &config,
        &files,
        &person(&["admin"]),
        &[elsewhere, written("Nope", "Nee", None)],
    );
    let said: Vec<String> = made
        .edits
        .iter()
        .map(|edited| match edited {
            Edited::Refused(refused @ Refused::Unknown(_)) => refused.to_string(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        said,
        [
            "the project has no catalog `lang/de.json` in `nl`; name one that its `[[catalog]]`s place",
            "`lang/en.json` has no message `Nope` in the source language; name one it has",
        ]
    );
}

#[test]
fn nothing_is_written_where_the_record_cannot_be_read_or_is_in_conflict() {
    let config = config("");
    let broken = files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (SIDECAR, "not json\n"),
    ]);
    let made = edited(
        &config,
        &broken,
        &person(&["admin"]),
        &[written("Bye", "Doei", None)],
    );
    assert_eq!(
        made.edits,
        [Edited::Refused(Refused::Unkept(
            "where the translations of `lang/nl.json` stand cannot be read; put its sidecar right first"
                .to_owned()
        ))]
    );
    let twice = format!(
        "{}\n{}",
        line("Hello", "reviewed", &fingerprint("Hello"), "person:a"),
        line("Hello", "approved", &fingerprint("Hello"), "person:b")
    );
    let conflicted = files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (SIDECAR, &twice),
    ]);
    let made = edited(
        &config,
        &conflicted,
        &person(&["admin"]),
        &[written("Hello", "Hoi", None)],
    );
    let [Edited::Refused(Refused::Unkept(why))] = made.edits.as_slice() else {
        panic!("{:?}", made.edits);
    };
    assert!(
        why.ends_with("; settle it in the conflict queue first"),
        "{why}"
    );
    assert_eq!(Refused::Unkept(why.clone()).to_string(), *why);
}

#[test]
fn a_file_that_cannot_take_a_translation_refuses_it() {
    let text = "[project]\nsource = \"en-US\"\nlocales = [\"de-DE\"]\n\
                [[catalog]]\nformat = \"fastlane\"\npath = \"fastlane/metadata/{locale}/*.txt\"\n\
                [checks]\nlength = \"error\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let files = files(&[
        ("fastlane/metadata/en-US/keywords.txt", "cheap,fast\n"),
        ("fastlane/metadata/en-US/name.txt", "App\n"),
    ]);
    let edit = |key: &str, text: &str| Edit {
        locale: locale("de-DE"),
        path: format!("fastlane/metadata/de-DE/{key}.txt"),
        ..written(key, text, None)
    };
    let keywords = "ä".repeat(60);
    let made = edited(
        &config,
        &files,
        &person(&["admin"]),
        &[edit("name", "Name\n"), edit("keywords", &keywords)],
    );
    let [
        Edited::Refused(Refused::Unwritable(why)),
        Edited::Failed(problems),
    ] = made.edits.as_slice()
    else {
        panic!("{:?}", made.edits);
    };
    assert!(why.starts_with("its file cannot take it"), "{why}");
    assert!(problems[0].what.contains("120 bytes"), "{problems:?}");
    assert_eq!(made.files, []);
}
