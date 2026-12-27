use std::sync::Arc;

use http::{Method, StatusCode};
use lunarlight_moth::TestHost;
use lunarlight_testkit::FakeFiles;
use serde_json::{Value, json};

use crate::testing::{
    As, DUTCH, ENGLISH, PORT, Sent, UNDONE, ask, config, files, host, person, problem, server, text,
};
use crate::{Server, local};

const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";

/// `reef edit`'s API over the files `of`.
fn edit(of: &[(&str, &str)]) -> (TestHost<Server>, Arc<FakeFiles>) {
    let files = files(of);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    let app = crate::app(server, None).unwrap();
    (host(local(app, PORT)), files)
}

/// The API over the files `of`, asked by somebody who holds `roles`.
fn asked_by(roles: &[&str], of: &[(&str, &str)]) -> TestHost<Server> {
    let server = server(config(""), &files(of), &Arc::new(Sent::default()));
    let app = crate::app(server, None).unwrap();
    host(app.admitting(As(person("ana", roles))))
}

/// The message `key` as `host` answers it, its version left out.
fn shown(host: &TestHost<Server>, key: &str) -> Value {
    let uri = format!("/api/message?locale=nl&path=lang/nl.json&key={key}");
    let (status, body) = ask(host, Method::GET, &uri, "", &[]);
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut shown: Value = serde_json::from_str(&body).unwrap();
    let version = shown.as_object_mut().unwrap().remove("version").unwrap();
    assert!(version.as_str().unwrap().contains(':'), "{version}");
    shown
}

fn check(host: &TestHost<Server>, body: &str) -> (StatusCode, String) {
    ask(host, Method::POST, "/api/message/check", body, &[])
}

#[test]
fn a_message_is_its_source_its_translation_and_what_the_checks_say() {
    let (host, _) = edit(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", "{\n    \"Paid on :date\": \"Betaald\"\n}\n"),
    ]);
    assert_eq!(
        shown(&host, "Paid%20on%20:date"),
        json!({
            "path": "lang/nl.json",
            "key": "Paid on :date",
            "source": [{"when": "", "text": "Paid on :date"}],
            "translation": [{"when": "", "text": "Betaald"}],
            "asked": [""],
            "state": "machine",
            "moves": ["reviewed"],
            "writable": true,
            "problems": [{
                "check": "placeholders",
                "severity": "error",
                "when": "",
                "what": "`:date` is missing",
            }],
        })
    );
    // One nobody translated is written, and moved nowhere.
    assert_eq!(
        shown(&host, "Bye"),
        json!({
            "path": "lang/nl.json",
            "key": "Bye",
            "source": [{"when": "", "text": "Bye"}],
            "translation": null,
            "asked": [""],
            "state": "missing",
            "moves": [],
            "writable": true,
            "problems": [],
        })
    );
    for (path, key) in [("lang/nl.json", "Nope"), ("lang/xx.json", "Bye")] {
        let uri = format!("/api/message?locale=nl&path={path}&key={key}");
        let unknown = problem(
            404,
            3,
            "No such message",
            &format!("The project has no message `{key}` in `{path}`."),
            UNDONE,
            "Name a message of a catalog the queue lists.",
        );
        assert_eq!(ask(&host, Method::GET, &uri, "", &[]), unknown, "{uri}");
    }
}

#[test]
fn a_translation_is_asked_for_each_plural_of_its_language() {
    let toml = "[project]\nsource = \"en\"\nlocales = [\"ar\"]\n\n\
                [[catalog]]\nformat = \"i18next\"\npath = \"lang/{locale}.json\"\n";
    let config = reef_config::read("reef.toml", toml).unwrap();
    let english = "{\"cart_one\": \"One item\", \"cart_other\": \"{{count}} items\"}\n";
    let files = files(&[("lang/en.json", english)]);
    let server = server(config, &files, &Arc::new(Sent::default()));
    let host = host(local(crate::app(server, None).unwrap(), PORT));
    let uri = "/api/message?locale=ar&path=lang/ar.json&key=cart";
    let (_, body) = ask(&host, Method::GET, uri, "", &[]);
    let shown: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        shown["asked"],
        json!(["zero", "one", "two", "few", "many", "other"]),
        "{body}"
    );
    let (_, project) = ask(&host, Method::GET, "/api/project", "", &[]);
    assert!(
        project.starts_with(
            r#"{"source":"en","direction":"ltr","locales":[{"locale":"ar","direction":"rtl","#
        ),
        "{project}"
    );
}

#[test]
fn what_a_person_may_do_with_a_message_is_what_the_workflow_lets_them() {
    let of = [("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)];
    for (roles, moves, writable) in [
        (&["reviewer"][..], json!(["reviewed"]), true),
        (&["translator"], json!([]), true),
        (&[], json!([]), false),
    ] {
        let shown = shown(&asked_by(roles, &of), "Hello");
        assert_eq!(shown["moves"], moves, "{roles:?}");
        assert_eq!(shown["writable"], json!(writable), "{roles:?}");
    }
}

#[test]
fn what_a_person_may_do_in_a_language_is_what_their_roles_let_them() {
    let of = [("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)];
    let may = |host: &TestHost<Server>| {
        let (_, body) = ask(host, Method::GET, "/api/project", "", &[]);
        let project: Value = serde_json::from_str(&body).unwrap();
        let may = &project["locales"][0]["may"];
        ["translate", "review", "approve"].map(|what| may[what].as_bool().unwrap())
    };
    for (roles, expected) in [
        (&["admin"][..], [true, true, true]),
        (&["reviewer"], [true, true, true]),
        (&["translator"], [true, false, false]),
        (&[], [false, false, false]),
    ] {
        assert_eq!(may(&asked_by(roles, &of)), expected, "{roles:?}");
    }
    // Where the last step names no role, it is a translator's, and anybody's
    // where the project says so.
    let simple = "[workflow]\npreset = \"simple\"\n";
    let open = format!("{simple}open_to = \"anyone\"\n");
    for (more, roles, expected) in [
        (simple, &["translator"][..], [true, false, true]),
        (simple, &[], [false, false, false]),
        (&open, &[], [false, false, true]),
    ] {
        let server = server(config(more), &files(&of), &Arc::new(Sent::default()));
        let app = crate::app(server, None).unwrap();
        let theirs = host(app.admitting(As(person("bo", roles))));
        assert_eq!(may(&theirs), expected, "{more} {roles:?}");
    }
}

#[test]
fn a_message_whose_record_is_in_conflict_or_does_not_read_is_not_written() {
    let apart = "{\"key\":\"Hello\",\"state\":\"machine\"}\n\
                 {\"key\":\"Hello\",\"state\":\"reviewed\"}\n";
    for (record, state) in [(apart, "conflict"), ("{\n", "missing")] {
        let (host, _) = edit(&[
            ("lang/en.json", ENGLISH),
            ("lang/nl.json", DUTCH),
            (SIDECAR, record),
        ]);
        let shown = shown(&host, "Hello");
        assert_eq!(shown["state"], state);
        assert_eq!(shown["moves"], json!([]), "{state}");
        assert_eq!(shown["writable"], json!(false), "{state}");
    }
}

#[test]
fn a_translation_is_checked_as_a_save_of_it_is_and_nothing_is_written() {
    let (host, files) = edit(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let missing =
        r#"{"check":"placeholders","severity":"error","when":"","what":"`:date` is missing"}"#;
    for (text, problems) in [("Betaald", missing), ("Betaald op :date", "")] {
        let drafted = format!(
            r#"{{"locale":"nl","path":"lang/nl.json","key":"Paid on :date","texts":[{{"when":"","text":"{text}"}}]}}"#
        );
        let checked = (StatusCode::OK, format!(r#"{{"problems":[{problems}]}}"#));
        assert_eq!(check(&host, &drafted), checked, "{text}");
    }
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    assert_eq!(text(&files, SIDECAR), None);
}

#[test]
fn a_check_is_a_translators_to_ask_of_a_message_there_is() {
    let of = [("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)];
    let drafted = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","texts":[]}"#;
    let refused = problem(
        403,
        9,
        "Not a translator of the language",
        "A translation into `nl` is checked for a translator of it.",
        UNDONE,
        "Ask an admin of the language for a translator's role in it.",
    );
    assert_eq!(check(&asked_by(&[], &of), drafted), refused);
    let host = asked_by(&["translator"], &of);
    let (status, body) = check(&host, drafted);
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(r#""check":"missing""#), "{body}");
    let (status, _) = check(&host, &drafted.replace("Bye", "Nope"));
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = check(&host, &drafted.replace("\"nl\"", "\"de\""));
    assert_eq!(status, StatusCode::NOT_FOUND);
}
