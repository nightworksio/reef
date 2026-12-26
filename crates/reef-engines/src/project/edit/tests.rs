use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use lunarlight_files::{Below, Files, FilesError, FilesErrorKind, Kept};
use lunarlight_testkit::{FakeClock, FakeFiles};
use reef_checks::{Guides, Said};
use reef_config::{Check, Config, Severity};
use reef_model::{Entry, Fingerprint, FormatId, Key, Locale, Message, Role, State, Syntax};
use reef_workflow::{Person, Refusal, Roles, Standing};

use super::{Edit, Edited, Edits, Judged, Judging, Refused, Wanted, edit, version};
use crate::project::{Project, Uncommitted, apply, commit};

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
    named("ana", roles)
}

fn named(id: &str, roles: &[&str]) -> Person {
    Person {
        id: id.to_owned(),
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
    let made = made(config, files, person, edits);
    let left = now(apply(files, &made.files));
    assert_eq!(left, Vec::new());
    made
}

fn paths(made: &Edits) -> Vec<&str> {
    made.files.iter().map(|file| file.path.as_str()).collect()
}

/// The record of `key` in `state`, moved by `by`, its text `text` where it
/// keeps one.
fn line(key: &str, state: &str, by: &str, text: Option<&str>) -> String {
    let source = fingerprint(key);
    let text = text.map_or_else(String::new, |text| {
        format!(",\"text\":\"{}\"", fingerprint(text))
    });
    format!(
        "{{\"key\":\"{key}\",\"state\":\"{state}\",\"fingerprint\":\"{source}\",\"by\":\"{by}\"{text},\"at\":\"{NOW}\"}}\n"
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
            changed: true,
            wrote: true,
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
        line("Bye", "reviewed", "person:ana", Some("Doei"))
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
    let [
        Edited::Written {
            state, warnings, ..
        },
    ] = made.edits.as_slice()
    else {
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
            changed: true,
            wrote: false,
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
            changed: true,
            wrote: false,
        }]
    );
    // Nobody saved its text in Reef: who wrote it is not known.
    let unknown = line("Hello", "outdated", "person:ana", Some("Hallo"));
    let unknown = unknown.replace(",\"text\"", ",\"author\":\"unknown\",\"text\"");
    assert_eq!(text(&files, SIDECAR).unwrap(), unknown);
}

#[test]
fn a_text_written_anew_lands_where_a_new_translation_of_theirs_starts() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let to = |state: &str| wanted("Hello", Wanted::Move(State::new(state)));
    let reviewer = named("bo", &["reviewer"]);
    // Each edit of a call is held to what was read before any of them.
    let made = edited(
        &config,
        &files,
        &reviewer,
        &[to("reviewed"), to("approved")],
    );
    assert_eq!(
        made.edits[1],
        Edited::Refused(Refused::Moved(Refusal::NoWay {
            from: State::new("machine"),
            to: State::new("approved"),
        }))
    );
    let made = edited(&config, &files, &reviewer, &[to("approved")]);
    assert!(
        matches!(made.edits[0], Edited::Written { .. }),
        "{:?}",
        made.edits
    );
    // The same text, without a state, stays where it stands.
    let same = [written("Hello", "Hallo", None)];
    let made = edited(&config, &files, &person(&["translator"]), &same);
    assert_eq!(
        made.edits,
        [Edited::Written {
            state: State::new("approved"),
            warnings: Vec::new(),
            changed: false,
            wrote: false,
        }]
    );
    // A text of their own is not the one that was approved.
    let again = [written("Hello", "Hoi", None)];
    let made = edited(&config, &files, &person(&["translator"]), &again);
    assert_eq!(
        made.edits,
        [Edited::Written {
            state: State::new("reviewed"),
            warnings: Vec::new(),
            changed: true,
            wrote: true,
        }]
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hoi\"\n}\n"
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        line("Hello", "reviewed", "person:ana", Some("Hoi"))
    );
    // Only a reviewer puts a translation in `approved`, and nothing leads
    // into `missing`.
    let at = |state: &str| written("Hello", "Hoi!", Some(state));
    let made = edited(
        &config,
        &files,
        &person(&["translator"]),
        &[at("approved"), at("missing")],
    );
    assert_eq!(
        made.edits,
        [
            Edited::Refused(Refused::Moved(Refusal::Role {
                needed: Role::new("reviewer"),
            })),
            Edited::Refused(Refused::Moved(Refusal::NoWay {
                from: State::new("missing"),
                to: State::new("missing"),
            })),
        ]
    );
    // Who holds no role may write a missing translation where an engine's
    // lands, and replaces none that is there.
    let nobody = named("cy", &[]);
    let made = edited(&config, &files, &nobody, &[written("Bye", "Doei", None)]);
    assert_eq!(made.edits, [written_in("machine")]);
    let replaced = [
        written("Hello", "Hoi!", None),
        written("Hello", "Hoi!", Some("machine")),
    ];
    let made = edited(&config, &files, &nobody, &replaced);
    let role = Edited::Refused(Refused::Moved(Refusal::Role {
        needed: Role::new("translator"),
    }));
    assert_eq!(made.edits, [role.clone(), role]);
}

/// The edit of `key` to `text`, in `to`.
fn rewritten(key: &str, text: &str, to: &str) -> Edit {
    written(key, text, Some(to))
}

/// The move of `key` to `to`.
fn moved(key: &str, to: &str) -> Edit {
    wanted(key, Wanted::Move(State::new(to)))
}

/// What each of `steps`, an edit by one person after another, came to.
fn steps(config: &Config, files: &FakeFiles, steps: &[(&Person, Edit)]) -> Vec<Edited> {
    let each = steps.iter();
    each.map(|(person, edit)| {
        let mut made = edited(config, files, person, std::slice::from_ref(edit)).edits;
        made.remove(0)
    })
    .collect()
}

/// A move to `state`, written: its text is as it was.
fn moved_in(state: &str) -> Edited {
    Edited::Written {
        state: State::new(state),
        warnings: Vec::new(),
        changed: true,
        wrote: false,
    }
}

fn written_in(state: &str) -> Edited {
    Edited::Written {
        state: State::new(state),
        warnings: Vec::new(),
        changed: true,
        wrote: true,
    }
}

const SOMEONE_ELSE: Edited = Edited::Refused(Refused::Moved(Refusal::SomeoneElse));

#[test]
fn who_wrote_a_translation_never_makes_a_move_that_needs_someone_else() {
    let config = config("[workflow]\npreset = \"strict\"\n");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let (ana, bo, cy) = (
        named("ana", &["reviewer"]),
        named("bo", &["reviewer"]),
        named("cy", &["reviewer"]),
    );
    let came = steps(
        &config,
        &files,
        &[
            (&ana, written("Bye", "Doei", None)),
            // Writing it again does not make it someone else's.
            (&ana, rewritten("Bye", "Dag", "reviewed-twice")),
            (&ana, moved("Bye", "reviewed-twice")),
            (&bo, moved("Bye", "reviewed-twice")),
        ],
    );
    assert_eq!(
        came,
        [
            written_in("reviewed"),
            SOMEONE_ELSE,
            SOMEONE_ELSE,
            moved_in("reviewed-twice"),
        ]
    );
    // The record says who wrote it besides who moved it last.
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        format!(
            "{{\"key\":\"Bye\",\"state\":\"reviewed-twice\",\"fingerprint\":\"{}\",\
             \"by\":\"person:bo\",\"author\":\"person:ana\",\"text\":\"{}\",\"at\":\"{NOW}\"}}\n",
            fingerprint("Bye"),
            fingerprint("Doei")
        )
    );
    let came = steps(
        &config,
        &files,
        &[
            // Its author may not approve it after someone else's review.
            (&ana, moved("Bye", "approved")),
            (&bo, moved("Bye", "approved")),
            // A text of their own does not stay where someone else put it.
            (&ana, rewritten("Bye", "Dag", "reviewed-twice")),
            (&cy, moved("Bye", "approved")),
        ],
    );
    assert_eq!(
        came,
        [
            SOMEONE_ELSE,
            SOMEONE_ELSE,
            SOMEONE_ELSE,
            moved_in("approved")
        ]
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Doei\"\n}\n"
    );
    // Without a state, a text of their own goes back to where one starts.
    let came = steps(&config, &files, &[(&cy, written("Bye", "Dag", None))]);
    assert_eq!(came, [written_in("reviewed")]);
}

/// A workflow of three reviews, each by someone other than the one before.
const REVIEWS: &str = r#"
[[workflow.state]]
id = "draft"
[[workflow.state]]
id = "checked"
[[workflow.state]]
id = "proofread"
[[workflow.state]]
id = "signed-off"
[[workflow.transition]]
from = "missing"
to = "draft"
role = "translator"
[[workflow.transition]]
from = "outdated"
to = "draft"
role = "translator"
[[workflow.transition]]
from = "draft"
to = "checked"
role = "reviewer"
someone_else = true
[[workflow.transition]]
from = "checked"
to = "proofread"
role = "reviewer"
someone_else = true
[[workflow.transition]]
from = "proofread"
to = "signed-off"
role = "reviewer"
someone_else = true
"#;

#[test]
fn a_workflow_of_many_reviews_holds_each_to_someone_other_than_its_writer() {
    let config = config(REVIEWS);
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let (ana, bo, cy, di) = (
        named("ana", &["reviewer"]),
        named("bo", &["reviewer"]),
        named("cy", &["reviewer"]),
        named("di", &["reviewer"]),
    );
    let came = steps(
        &config,
        &files,
        &[
            (&ana, written("Bye", "Doei", None)),
            (&ana, moved("Bye", "checked")),
            (&ana, rewritten("Bye", "Dag", "checked")),
            (&bo, moved("Bye", "checked")),
            (&ana, rewritten("Bye", "Dag", "proofread")),
            (&ana, moved("Bye", "proofread")),
            (&cy, moved("Bye", "proofread")),
            (&ana, rewritten("Bye", "Dag", "proofread")),
            (&ana, moved("Bye", "signed-off")),
            (&di, moved("Bye", "signed-off")),
        ],
    );
    assert_eq!(
        came,
        [
            written_in("draft"),
            SOMEONE_ELSE,
            SOMEONE_ELSE,
            moved_in("checked"),
            SOMEONE_ELSE,
            SOMEONE_ELSE,
            moved_in("proofread"),
            SOMEONE_ELSE,
            SOMEONE_ELSE,
            moved_in("signed-off"),
        ]
    );
    // A reviewer who writes it anew is its author, and sends it back.
    let came = steps(
        &config,
        &files,
        &[
            (&di, rewritten("Bye", "Dag", "signed-off")),
            (&di, written("Bye", "Dag", None)),
            (&di, moved("Bye", "checked")),
            (&ana, moved("Bye", "checked")),
        ],
    );
    assert_eq!(
        came,
        [
            SOMEONE_ELSE,
            written_in("draft"),
            SOMEONE_ELSE,
            moved_in("checked")
        ]
    );
}

#[test]
fn an_edit_in_a_language_the_project_is_not_translated_into_is_refused() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let into = |tag: &str| Edit {
        locale: locale(tag),
        path: format!("lang/{tag}.json"),
        ..written("Bye", "Tschüss", None)
    };
    let made = edited(
        &config,
        &files,
        &person(&["admin"]),
        &[into("de"), into("en")],
    );
    let unlisted = |tag: &str| {
        Edited::Refused(Refused::Unknown(format!(
            "`{tag}` is not a language the project is translated into; \
             add it to `locales` in reef.toml, or name one of them"
        )))
    };
    assert_eq!(made.edits, [unlisted("de"), unlisted("en")]);
    assert_eq!(made.files, []);
    assert_eq!(text(&files, "lang/de.json"), None);
    assert_eq!(text(&files, "lang/en.json").unwrap(), ENGLISH);
}

#[test]
fn a_language_is_held_to_its_own_rules_however_the_edit_spells_it() {
    let text = "[project]\nsource = \"en\"\nlocales = [\"he\"]\n\n\
                [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n\
                [checks]\nplaceholders = { locale = { he = \"warn\" } }\n\
                [workflow.locale.he]\npreset = \"strict\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let files = files(&[("lang/en.json", ENGLISH)]);
    // `iw` is how `he` was once written.
    let in_hebrew = |id: &str| Person {
        id: id.to_owned(),
        roles: Roles {
            locales: [(locale("he"), vec![Role::new("reviewer")])].into(),
            ..Roles::default()
        },
    };
    let iw = |edit: Edit| Edit {
        locale: locale("iw"),
        path: "lang/he.json".to_owned(),
        ..edit
    };
    let made = edited(
        &config,
        &files,
        &in_hebrew("ana"),
        &[iw(written("Paid on :date", "שולם", None))],
    );
    let [
        Edited::Written {
            state, warnings, ..
        },
    ] = made.edits.as_slice()
    else {
        panic!("{:?}", made.edits);
    };
    assert_eq!(state.as_str(), "reviewed");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].check, Check::Placeholders);
    assert_eq!(warnings[0].severity, Severity::Warn);
    assert_eq!(
        paths(&made),
        [
            ".reef/memory/en-he.jsonl",
            ".reef/state/he/lang/he.json.jsonl",
            "lang/he.json"
        ]
    );
    let made = edited(
        &config,
        &files,
        &in_hebrew("bo"),
        &[iw(moved("Paid on :date", "reviewed-twice"))],
    );
    // A move is held to the checks as a text is, as the gate holds it.
    assert_eq!(
        made.edits,
        [Edited::Written {
            state: State::new("reviewed-twice"),
            warnings: warnings.clone(),
            changed: true,
            wrote: false,
        }]
    );
}

#[test]
fn a_judgement_is_of_a_language_the_project_is_translated_into() {
    let config = config("");
    let person = person(&["admin"]);
    let judging = Judging {
        config: &config,
        person: &person,
        at: NOW.parse().unwrap(),
    };
    let source = entry("Bye", "Bye");
    let missing = Standing::missing();
    let message = Judged {
        source: &source,
        format: FormatId::LaravelJson,
        existing: None,
        standing: &missing,
        limit: None,
        guides: Guides::default(),
    };
    let german = Edit {
        locale: locale("de"),
        ..written("Bye", "Tschüss", None)
    };
    let Err(Edited::Refused(Refused::Unknown(why))) = judging.judge(&german, &message) else {
        panic!("judged");
    };
    assert!(why.starts_with("`de` is not a language"), "{why}");
    let verdict = judging
        .judge(&written("Bye", "Doei", None), &message)
        .unwrap();
    assert_eq!(verdict.texts, [Said::new("", "Doei")]);
    assert_eq!(verdict.now.state.as_str(), "reviewed");
    assert!(verdict.learns);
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
    let english = entry("Hello", "Hello");
    let seen = version(&english, Some(&hallo), &machine);
    let source = Fingerprint::of(&english);
    assert_eq!(
        seen,
        format!("{source}:{}:machine", Fingerprint::of(&hallo))
    );
    let unseen = version(&english, None, &Standing::missing());
    assert_eq!(unseen, format!("{source}:-:missing"));
    // A change to the source alone is a change to what was seen.
    assert_ne!(version(&entry("Hello", "Hi"), Some(&hallo), &machine), seen);
    let at = |seen: &str| Edit {
        seen: Some(seen.to_owned()),
        ..written("Hello", "Hoi", None)
    };
    let made = edited(&config, &files, &person(&["admin"]), &[at(&unseen)]);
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
        line("Hello", "reviewed", "person:a", None),
        line("Hello", "approved", "person:b", None)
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

#[test]
fn edits_of_one_catalog_are_written_together() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let edits = [
        written("Bye", "Doei", None),
        written("Paid on :date", "Betaald op :date", None),
    ];
    let made = edited(&config, &files, &person(&["translator"]), &edits);
    assert_eq!(made.edits, [written_in("reviewed"), written_in("reviewed")]);
    assert_eq!(
        paths(&made),
        [".reef/memory/en-nl.jsonl", SIDECAR, "lang/nl.json"]
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        // New keys come after those there, in the order they were written.
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Doei\",\n    \"Paid on :date\": \"Betaald op :date\"\n}\n"
    );
}

/// Files that hold what `files` holds, and refuse to write `refused`.
struct Refusing<'f> {
    files: &'f FakeFiles,
    refused: &'static str,
}

impl Files for Refusing<'_> {
    fn read(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        self.files.read(path, most)
    }

    fn write(
        &self,
        path: &Below,
        contents: Vec<u8>,
        kept: Kept,
    ) -> impl Future<Output = Result<(), FilesError>> + Send {
        let refused = (path.as_str() == self.refused)
            .then(|| FilesError::new(FilesErrorKind::Refused, path, "read-only"));
        let written = refused.map_or_else(|| now(self.files.write(path, contents, kept)), Err);
        std::future::ready(written)
    }

    fn remove(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
        self.files.remove(path)
    }
}

/// What `edits` by `person` come to over `files`, nothing written yet.
fn made(config: &Config, files: &FakeFiles, person: &Person, edits: &[Edit]) -> Edits {
    let paths = files.paths();
    let project = Project {
        config,
        files,
        paths: &paths,
        code: None,
    };
    let clock = FakeClock::at(NOW.parse().unwrap());
    now(edit(&project, person, edits, &clock)).unwrap()
}

#[test]
fn of_two_edits_that_read_the_same_the_first_written_wins_and_the_other_writes_nothing() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let ana = made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    let bo = made(
        &config,
        &files,
        &named("bo", &["translator"]),
        &[written("Bye", "Dag", None)],
    );
    assert_eq!(now(commit(&files, &bo.files)), Ok(()));
    assert_eq!(
        now(commit(&files, &ana.files)),
        Err(Uncommitted::Changed(".reef/memory/en-nl.jsonl".to_owned()))
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Dag\"\n}\n"
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        line("Bye", "reviewed", "person:bo", Some("Dag"))
    );
}

#[test]
fn a_record_that_cannot_be_written_leaves_its_catalog_and_the_memory_as_they_were() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let made = made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    let refusing = Refusing {
        files: &files,
        refused: SIDECAR,
    };
    assert_eq!(
        now(commit(&refusing, &made.files)),
        Err(Uncommitted::Unwritten {
            path: SIDECAR.to_owned(),
            why: format!("it cannot be written: {SIDECAR}: the platform refused: read-only"),
        })
    );
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    assert_eq!(text(&files, SIDECAR), None);
    // The memory was written first, and is taken back.
    assert_eq!(text(&files, ".reef/memory/en-nl.jsonl"), None);
    // A memory that was there is put back as it was.
    let memory = r#"{"source":"Hello","target":"Hallo","key":"Hello","origin":"human:ana","state":"reviewed","at":"2026-12-01T00:00:00Z"}
"#;
    let files = self::files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (".reef/memory/en-nl.jsonl", memory),
    ]);
    let made = self::made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    let refusing = Refusing {
        files: &files,
        refused: "lang/nl.json",
    };
    let refused = now(commit(&refusing, &made.files));
    assert!(
        matches!(refused, Err(Uncommitted::Unwritten { .. })),
        "{refused:?}"
    );
    assert_eq!(text(&files, ".reef/memory/en-nl.jsonl").unwrap(), memory);
    assert_eq!(text(&files, SIDECAR), None);
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    // A path that leads out of the project is no file to write.
    let outside = [crate::project::Written {
        path: "../x".to_owned(),
        before: None,
        after: Vec::new(),
    }];
    assert_eq!(
        now(commit(&files, &outside)),
        Err(Uncommitted::Changed("../x".to_owned()))
    );
}
