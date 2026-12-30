//! A message the files and the store each changed: listed, held back, and
//! chosen by whom the workflow lets.

use std::sync::Arc;

use http::{Method, StatusCode};
use lunarlight_files::{Below, Kept};
use lunarlight_moth::TestHost;
use lunarlight_store::StoreError;
use lunarlight_testkit::{FakeFiles, FakeKv, answered};
use reef_config::Config;
use reef_store::{Hybrid, Queue};
use reef_workflow::Standing;

use crate::testing::{NOW, UNDONE, ask, person, problem, text};
use crate::truth::tests::{
    Between, SIDECAR, all, ana, fill, get, keep, nl, of, over, project, put, save, space, stand,
    standing, stored,
};
use crate::{Server, Store};

const CONFLICTS: &str = "/api/conflicts?locale=nl";

fn write(files: &FakeFiles, path: &str, text: &str) {
    let path = Below::new(path).unwrap();
    files
        .hold_file(&path, text.as_bytes(), Kept::SHARED)
        .unwrap();
}

/// The settings of a project in `hybrid` truth, with `more`.
fn hybrid(more: &str) -> Config {
    of("hybrid", more)
}

/// A project whose `Hello` the files and the store each changed: to `Hoi` in
/// the files, where nobody said anything of it, and to `Dag` in the store,
/// where Cy moved it to `state`.
fn apart(state: &str, more: &str) -> (Arc<FakeFiles>, Arc<FakeKv>) {
    let (files, kv) = (project(&[]), Arc::new(FakeKv::default()));
    let config = hybrid(more);
    fill(&config, &files, &kv);
    write(&files, "lang/nl.json", "{\n    \"Hello\": \"Hoi\"\n}\n");
    keep(&kv, "Hello", "Dag");
    stand(&kv, "Hello", state, "Dag");
    fill(&config, &files, &kv);
    (files, kv)
}

fn asked(files: &Arc<FakeFiles>, kv: &Arc<FakeKv>, more: &str, roles: &[&str]) -> TestHost<Server> {
    over(
        hybrid(more),
        files,
        Arc::clone(kv) as Store,
        person("bo", roles),
    )
}

fn conflicts(host: &TestHost<Server>) -> serde_json::Value {
    let (status, body) = get(host, CONFLICTS);
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// The id of the side `side` of the first conflict.
fn id(host: &TestHost<Server>, side: usize) -> String {
    let id = &conflicts(host)[0]["sides"][side]["id"];
    id.as_str().unwrap().to_owned()
}

fn settle(host: &TestHost<Server>, id: &str) -> (StatusCode, String) {
    let body = format!(r#"{{"locale":"NL","path":"lang/nl.json","key":"Hello","choice":"{id}"}}"#);
    ask(host, Method::POST, "/api/conflicts/settle", &body, &[])
}

/// The fingerprint of the source of `Hello`.
fn hello() -> reef_model::Fingerprint {
    let message = reef_model::Message::new(reef_model::Syntax::Plain, "Hello");
    reef_model::Fingerprint::of_message(&message)
}

const BASE: usize = 0;
const FILE: usize = 1;
const STORE: usize = 2;

fn moved_since() -> (StatusCode, String) {
    problem(
        409,
        18,
        "It moved since",
        "`Hello` changed since its conflict was read.",
        "Nothing was written over.",
        "Read its conflict again, and choose from what it is now.",
    )
}

#[test]
fn a_message_changed_on_both_sides_is_listed_with_what_each_holds() {
    let (files, kv) = apart("approved", "");
    let host = asked(&files, &kv, "", &[]);
    let listed = conflicts(&host);
    let [base, file, store] = [BASE, FILE, STORE].map(|side| id(&host, side));
    assert!(base != file && file != store && base != store);
    let texts = |text: &str| serde_json::json!([{"when": "", "text": text}]);
    let what = "`Hello` says one thing in the file and another in the store";
    assert_eq!(
        listed,
        serde_json::json!([{
            "path": "lang/nl.json",
            "key": "Hello",
            "what": what,
            "choices": [],
            "sides": [
                {"side": "base", "id": base, "texts": texts("Hallo"), "state": null, "by": null, "at": null},
                {"side": "file", "id": file, "texts": texts("Hoi"), "state": null, "by": null, "at": null},
                {"side": "store", "id": store, "texts": texts("Dag"), "state": "approved", "by": "person:cy", "at": null},
            ],
        }])
    );
    // The queue shows it as one in conflict, and names it.
    let (_, queue) = get(&host, "/api/queue?locale=nl&state=conflict");
    let queue: serde_json::Value = serde_json::from_str(&queue).unwrap();
    assert_eq!(queue["messages"][0]["key"], "Hello");
    assert_eq!(queue["messages"][0]["translation"], "Dag");
    let noted = serde_json::json!([{"path": "lang/nl.json", "what": what}]);
    assert_eq!(queue["conflicts"], noted);
}

#[test]
fn a_message_in_conflict_is_nobody_s_to_edit_until_somebody_chose() {
    let (files, kv) = apart("approved", "");
    let host = asked(&files, &kv, "", &["admin"]);
    let (_, shown) = get(&host, "/api/message?locale=nl&path=lang/nl.json&key=Hello");
    let shown: serde_json::Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(shown["state"], "conflict");
    assert_eq!(shown["moves"], serde_json::json!([]));
    assert_eq!(shown["writable"], false);
    let before = all(&kv);
    let refused = r#""outcome":"refused","why":"unkept","what":"`Hello` says one thing in the file and another in the store","todo":"settle it in the conflict queue first""#;
    assert_eq!(
        put(&host, &save(&host, "Hello", "Hee")),
        (StatusCode::CONFLICT, format!("{{{refused}}}"))
    );
    assert_eq!(all(&kv), before);
    // Of many, the others are made, each answered in its place.
    assert_eq!(put(&host, &save(&host, "Bye", "Doei")).0, StatusCode::OK);
    let bulk = r#"{"locale":"nl","action":"outdated","messages":[{"path":"lang/nl.json","key":"Hello"},{"path":"lang/nl.json","key":"Bye"}]}"#;
    let (status, body) = ask(&host, Method::POST, "/api/bulk", bulk, &[]);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        format!(
            r#"{{"outcomes":[{{"path":"lang/nl.json","key":"Hello",{refused}}},{{"path":"lang/nl.json","key":"Bye","outcome":"written","state":"outdated","warnings":[]}}]}}"#
        )
    );
}

#[test]
fn the_side_chosen_is_written_by_the_next_sync_and_who_chose_is_kept() {
    // One nothing was recorded of is given no other's approval.
    let untracked = |text: &str| Standing {
        by: None,
        fingerprint: Some(hello()),
        at: Some(NOW.parse().unwrap()),
        ..standing("machine", "", text)
    };
    for (side, says, state, stands) in [
        (
            STORE,
            "Dag",
            "approved",
            Some(standing("approved", "cy", "Dag")),
        ),
        (FILE, "Hoi", "machine", Some(untracked("Hoi"))),
        (BASE, "Hallo", "machine", Some(untracked("Hallo"))),
    ] {
        let (files, kv) = apart("approved", "");
        let host = asked(&files, &kv, "", &["reviewer"]);
        let chosen = id(&host, side);
        let answer = (StatusCode::OK, format!(r#"{{"state":"{state}"}}"#));
        assert_eq!(settle(&host, &chosen), answer, "{says}");
        assert_eq!(conflicts(&host), serde_json::json!([]));
        let history = "/api/message/history?locale=nl&path=lang/nl.json&key=Hello";
        let event =
            format!(r#"[{{"by":"person:bo","at":"{NOW}","state":"{state}","wrote":false}}]"#);
        assert_eq!(get(&host, history).1, event);
        fill(&hybrid(""), &files, &kv);
        assert_eq!(
            stored(&kv, "Hello"),
            (Some(says.to_owned()), stands),
            "{says}"
        );
        let record = text(&files, SIDECAR).unwrap();
        assert!(
            record.contains(&format!("\"state\":\"{state}\"")),
            "{record}"
        );
        let file = text(&files, "lang/nl.json").unwrap();
        assert_eq!(file, format!("{{\n    \"Hello\": \"{says}\"\n}}\n"));
        assert_eq!(conflicts(&host), serde_json::json!([]));
        // Nothing is left to choose.
        assert_eq!(settle(&host, &chosen).0, StatusCode::NOT_FOUND);
    }
}

#[test]
fn a_message_gone_from_one_side_may_be_taken_out_of_the_other() {
    let (files, kv) = (project(&[]), Arc::new(FakeKv::default()));
    fill(&hybrid(""), &files, &kv);
    write(&files, "lang/nl.json", "{}\n");
    keep(&kv, "Hello", "Dag");
    fill(&hybrid(""), &files, &kv);
    let host = asked(&files, &kv, "", &["reviewer"]);
    assert_eq!(
        conflicts(&host)[0]["sides"][FILE]["texts"],
        serde_json::Value::Null
    );
    let answer = (
        StatusCode::OK,
        r#"{"state":"missing","waits":true}"#.to_owned(),
    );
    assert_eq!(settle(&host, &id(&host, FILE)), answer);
    // The store holds what it did until then.
    assert_eq!(stored(&kv, "Hello").0.as_deref(), Some("Dag"));
    fill(&hybrid(""), &files, &kv);
    assert_eq!(stored(&kv, "Hello"), (None, None));
}

#[test]
fn a_base_that_holds_no_message_is_not_to_be_taken_back() {
    let (files, kv) = (project(&[]), Arc::new(FakeKv::default()));
    fill(&hybrid(""), &files, &kv);
    write(
        &files,
        "lang/nl.json",
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Dag\"\n}\n",
    );
    keep(&kv, "Bye", "Doei");
    fill(&hybrid(""), &files, &kv);
    let host = asked(&files, &kv, "", &["reviewer"]);
    let base = &conflicts(&host)[0]["sides"][BASE];
    assert_eq!(
        (&base["id"], &base["texts"]),
        (&serde_json::Value::Null, &serde_json::Value::Null)
    );
}

#[test]
fn choosing_is_a_reviewer_s_and_no_way_around_the_workflow() {
    let (files, kv) = apart("approved", "");
    let before = all(&kv);
    let translator = asked(&files, &kv, "", &["translator"]);
    let store = id(&translator, STORE);
    assert_eq!(
        settle(&translator, &store),
        problem(
            403,
            15,
            "Not a reviewer of the language",
            "A conflict in `nl` is settled by a reviewer of it.",
            UNDONE,
            "Ask a reviewer of the language to settle it."
        )
    );
    // Whoever wrote a text is not the one who takes it as approved, where
    // that needs somebody else.
    let strict = "[workflow]\npreset = \"strict\"\n";
    let (own, kept) = apart("approved", strict);
    let writer = over(
        hybrid(strict),
        &own,
        Arc::clone(&kept) as Store,
        person("cy", &["admin"]),
    );
    let theirs = id(&writer, STORE);
    let refused = settle(&writer, &theirs);
    assert_eq!(refused.0, StatusCode::FORBIDDEN);
    assert!(refused.1.contains("REEF-SERVER-17"), "{}", refused.1);
    assert_eq!(all(&kv), before);
    assert_eq!(conflicts(&writer)[0]["sides"][STORE]["id"], theirs.as_str());
}

#[test]
fn a_side_whose_record_is_of_another_text_approves_nothing_of_the_one_there() {
    let (files, kv) = apart("approved", "");
    // Its record says no more which text was approved.
    let sheet = nl();
    let queue = Queue::new(&*kv, space());
    let mut queued = answered(queue.of(&sheet))
        .unwrap()
        .unwrap()
        .queued
        .remove(0);
    if let reef_store::Conflict::Message { standings, .. } = &mut queued.conflict {
        standings.store = Some(standing("approved", "cy", "Hee"));
    }
    answered(queue.put(&queued)).unwrap().unwrap();
    stand(&kv, "Hello", "approved", "Hee");
    let host = asked(&files, &kv, "", &["reviewer"]);
    let answer = (StatusCode::OK, r#"{"state":"machine"}"#.to_owned());
    assert_eq!(settle(&host, &id(&host, STORE)), answer);
    let (says, stands) = stored(&kv, "Hello");
    assert_eq!(says.as_deref(), Some("Dag"));
    let stands = stands.unwrap();
    assert_eq!(stands.state.as_str(), "machine");
    assert_eq!(stands.by.unwrap().to_string(), "person:bo");
    // The next sync has the file say so too.
    fill(&hybrid(""), &files, &kv);
    assert!(text(&files, "lang/nl.json").unwrap().contains("Dag"));
    assert!(text(&files, SIDECAR).unwrap().contains("machine"));
}

#[test]
fn a_choice_made_of_what_is_no_more_there_is_none() {
    let (files, kv) = apart("approved", "");
    let host = asked(&files, &kv, "", &["reviewer"]);
    let store = id(&host, STORE);
    assert_eq!(settle(&host, "store"), moved_since());
    // Another key of the same catalog, and the same key of another, are in none.
    for (path, key) in [("lang/nl.json", "Bye"), ("lang/de.json", "Hello")] {
        let other =
            format!(r#"{{"locale":"nl","path":"{path}","key":"{key}","choice":"{store}"}}"#);
        let (status, body) = ask(&host, Method::POST, "/api/conflicts/settle", &other, &[]);
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert!(body.contains("REEF-SERVER-16"), "{body}");
    }
    // The file changed again, and a sync found it.
    write(&files, "lang/nl.json", "{\n    \"Hello\": \"Hee\"\n}\n");
    fill(&hybrid(""), &files, &kv);
    assert_ne!(id(&host, STORE), store);
    assert_eq!(settle(&host, &store), moved_since());
    assert_eq!(conflicts(&host).as_array().unwrap().len(), 1);
}

#[test]
fn a_choice_another_sync_came_before_is_told_so_and_one_the_store_did_not_take() {
    // A sync comes just before the base is written.
    let (files, kv) = apart("approved", "");
    let again = Arc::clone(&files);
    let meddled = Between::after(&kv, 0, move |kv| {
        write(&again, "lang/nl.json", "{\n    \"Hello\": \"Hee\"\n}\n");
        fill(&hybrid(""), &again, kv);
        Ok(())
    });
    let reviewer = || person("bo", &["reviewer"]);
    let host = over(hybrid(""), &files, meddled, reviewer());
    assert_eq!(settle(&host, &id(&host, STORE)), moved_since());

    let (files, kv) = apart("approved", "");
    let before = all(&kv);
    let away = |_: &FakeKv| Err(StoreError::refused("postgres://reef:s3cret@db"));
    let host = over(hybrid(""), &files, Between::after(&kv, 0, away), reviewer());
    let (status, body) = settle(&host, &id(&host, STORE));
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(!body.contains("s3cret"), "{body}");
    assert_eq!(all(&kv), before);
}

#[test]
fn a_store_that_does_not_answer_for_its_conflicts_is_said() {
    let (files, kv) = apart("approved", "");
    let host = asked(&files, &kv, "", &["reviewer"]);
    kv.fail_next(StoreError::unavailable("away"));
    let (status, body) = get(&host, CONFLICTS);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body.contains("REEF-SERVER-14"), "{body}");
}

#[test]
fn where_a_translation_stands_is_settled_in_the_files_and_leaves_the_queue() {
    let line = |state: &str, by: &str| {
        let change = reef_workflow::Change {
            key: reef_model::Key::new("Hello"),
            was: Vec::new(),
            now: Some(standing(state, by, "Hallo")),
        };
        reef_workflow::Sidecar::parse("").unwrap().write(&[change])
    };
    let twice = line("machine", "bo") + &line("reviewed", "cy");
    let files = project(&[(SIDECAR, &twice)]);
    let kv = Arc::new(FakeKv::default());
    let config = hybrid("");
    fill(&config, &files, &kv);
    let host = over(hybrid(""), &files, Arc::clone(&kv) as Store, ana());
    let queue = || -> serde_json::Value {
        serde_json::from_str(&get(&host, "/api/queue?locale=nl").1).unwrap()
    };
    let what =
        "`Hello` was moved on two branches, to `machine` and `reviewed`; choose where it stands";
    let noted = serde_json::json!([{"path": "lang/nl.json", "what": what}]);
    assert_eq!(queue()["conflicts"], noted);
    let listed = conflicts(&host);
    assert_eq!(listed[0]["what"], what);
    assert_eq!(listed[0].get("sides"), None);
    let id = listed[0]["choices"][1]["id"].as_str().unwrap();
    let answer = (StatusCode::OK, r#"{"state":"reviewed"}"#.to_owned());
    assert_eq!(settle(&host, id), answer);
    assert_eq!(text(&files, SIDECAR).unwrap(), line("reviewed", "cy"));
    assert_eq!(queue()["conflicts"], serde_json::json!([]));
    let paths = files.paths();
    let clock = lunarlight_testkit::FakeClock::at(NOW.parse().unwrap());
    let hybrid = Hybrid::new(&config, &*files, &*kv, space());
    let synced = answered(hybrid.sync(&paths, &clock, false)).unwrap();
    assert!(synced.is_settled(), "{synced:?}");
    assert_eq!(
        stored(&kv, "Hello").1,
        Some(standing("reviewed", "cy", "Hallo"))
    );
}

#[test]
fn each_side_names_whoever_moved_it_where_the_sign_in_knows_their_name() {
    let (files, kv) = apart("approved", "");
    let sent = Arc::default();
    let mut server = crate::testing::server(hybrid(""), &files, &sent);
    server.store = Some((kv as Store, space()));
    server.names = Some(Arc::new(|_| {
        Box::pin(std::future::ready(
            [("cy".to_owned(), "Cy B".to_owned())].into(),
        ))
    }));
    let app = crate::app(server, None).unwrap();
    let host = crate::testing::host(app.before(crate::testing::As(ana())));
    let sides = &conflicts(&host)[0]["sides"];
    assert_eq!(sides[STORE]["name"], "Cy B");
    assert_eq!(sides[FILE].get("name"), None);
}
