use std::sync::Arc;

use http::{Method, StatusCode};
use lunarlight_files::{Below, Entry, Files, FilesError, Kept, Place};
use lunarlight_moth::TestHost;
use lunarlight_testkit::{FakeFiles, FakeKv, answered};
use reef_store::{Notes, Space};
use reef_workflow::Person;

use crate::testing::{
    As, DUTCH, ENGLISH, NOW, Sent, UNDONE, Unwritable, ask, config, files, host, other_calls_of,
    person, problem, server, text,
};
use crate::{Server, Store};

const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";

/// `Hello`, moved to `machine` on one branch and to `reviewed` on another.
fn twice() -> String {
    format!(
        "{}\n{}\n",
        r#"{"key":"Hello","state":"machine","by":"engine:deepl"}"#,
        r#"{"key":"Hello","state":"reviewed","by":"person:ana"}"#
    )
}

fn project(sidecar: &str) -> Arc<FakeFiles> {
    files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (SIDECAR, sidecar),
    ])
}

fn hosted(server: Server, who: Person) -> TestHost<Server> {
    host(crate::app(server, None).unwrap().admitting(As(who)))
}

/// The conflicts `host` lists.
fn conflicts(host: &TestHost<Server>) -> serde_json::Value {
    let (status, body) = ask(host, Method::GET, "/api/conflicts?locale=nl", "", &[]);
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// The id of the choice `at` of the one conflict `host` lists.
fn choice(host: &TestHost<Server>, at: usize) -> String {
    let conflicts = conflicts(host);
    conflicts[0]["choices"][at]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// `Hello` of the catalog at `path` settled as the choice `id`.
fn settle_in(host: &TestHost<Server>, path: &str, id: &str) -> (StatusCode, String) {
    let body = format!(r#"{{"locale":"NL","path":"{path}","key":"Hello","choice":"{id}"}}"#);
    ask(host, Method::POST, "/api/conflicts/settle", &body, &[])
}

fn settle(host: &TestHost<Server>, id: &str) -> (StatusCode, String) {
    settle_in(host, "lang/nl.json", id)
}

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

/// The fingerprint a record keeps of `text`, and of its source.
fn print(text: &str) -> String {
    let message = reef_model::Message::new(reef_model::Syntax::Plain, text);
    reef_model::Fingerprint::of_message(&message).to_string()
}

#[test]
fn a_key_moved_on_two_branches_takes_the_standing_named_and_says_who_chose_it() {
    // Both reviewed it, Ana the text there now and Cy another.
    let ana = format!(
        r#"{{"key":"Hello","state":"reviewed","by":"person:ana","text":"{}"}}"#,
        print("Hallo")
    );
    let cy = format!(
        r#"{{"key":"Hello","state":"reviewed","by":"person:cy","text":"{}","at":"2026-12-01T00:00:00Z"}}"#,
        print("Hoi")
    );
    let files = project(&format!("{cy}\n{ana}\n"));
    let kv = Arc::new(FakeKv::default());
    let mut server = server(config(""), &files, &Arc::new(Sent::default()));
    server.notes = Some(Notes::new(Arc::clone(&kv) as Store, Space::new("app")));
    let reviewer = hosted(server, person("bo", &["reviewer"]));
    let listed = conflicts(&reviewer);
    let (one, two) = (choice(&reviewer, 0), choice(&reviewer, 1));
    assert_ne!(one, two);
    let offered = |id: &str, by: &str, at: Option<&str>, current: bool| serde_json::json!({"id": id, "state": "reviewed", "by": by, "at": at, "file": false, "current": current});
    assert_eq!(
        listed,
        serde_json::json!([{
            "path": "lang/nl.json",
            "key": "Hello",
            "what": "`Hello` was moved on two branches, to `reviewed` and `reviewed`; choose where it stands",
            "choices": [offered(&one, "person:cy", Some("2026-12-01T00:00:00Z"), false), offered(&two, "person:ana", None, true)],
        }])
    );
    // A state is no choice.
    assert_eq!(settle(&reviewer, "reviewed"), moved_since());
    assert_eq!(
        settle(&reviewer, &two),
        (StatusCode::OK, r#"{"state":"reviewed"}"#.to_owned())
    );
    // As it was given, by whom it was given.
    assert_eq!(text(&files, SIDECAR).unwrap(), format!("{ana}\n"));
    // Who settled it is in the history of the project's language.
    let history = "/api/message/history?locale=nl&path=lang/nl.json&key=Hello";
    assert_eq!(
        ask(&reviewer, Method::GET, history, "", &[]),
        (
            StatusCode::OK,
            format!(r#"[{{"by":"person:bo","at":"{NOW}","state":"reviewed","wrote":false}}]"#)
        )
    );
    // It is in conflict no more.
    assert_eq!(
        settle(&reviewer, &two),
        problem(
            404,
            16,
            "No such conflict",
            "`Hello` in `lang/nl.json` is in no conflict.",
            UNDONE,
            "Name a key the conflicts of its language list."
        )
    );
}

#[test]
fn a_standing_of_another_text_approves_none_of_the_one_there() {
    let approved = format!(
        r#"{{"key":"Hello","state":"approved","by":"person:cy","text":"{}"}}"#,
        print("Hoi")
    );
    let machine = format!(
        r#"{{"key":"Hello","state":"machine","by":"engine:deepl","text":"{}"}}"#,
        print("Hallo")
    );
    let files = project(&format!("{approved}\n{machine}\n"));
    let reviewer = hosted(
        server(config(""), &files, &Arc::new(Sent::default())),
        person("bo", &["reviewer"]),
    );
    assert_eq!(
        settle(&reviewer, &choice(&reviewer, 0)),
        (StatusCode::OK, r#"{"state":"machine"}"#.to_owned())
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        format!(
            "{{\"key\":\"Hello\",\"state\":\"machine\",\"by\":\"person:bo\",\"author\":\"engine:deepl\",\"text\":\"{}\",\"at\":\"{NOW}\"}}\n",
            print("Hallo")
        )
    );
}

#[test]
fn settling_is_no_way_past_a_step_that_needs_someone_else() {
    let kept = |by: &str, state: &str| {
        format!(
            r#"{{"key":"Hello","state":"{state}","by":"person:{by}","author":"person:ana","text":"{}"}}"#,
            print("Hallo")
        )
    };
    let record = format!(
        "{}\n{}\n",
        kept("cy", "reviewed"),
        kept("bo", "reviewed-twice")
    );
    let files = project(&record);
    let strict = || config("[workflow]\npreset = \"strict\"\n");
    let ana = hosted(
        server(strict(), &files, &Arc::new(Sent::default())),
        person("ana", &["reviewer"]),
    );
    assert_eq!(
        settle(&ana, &choice(&ana, 1)),
        problem(
            403,
            17,
            "Not theirs to settle so",
            "`Hello` is not settled so: the move needs someone other than who made the one before.",
            UNDONE,
            "Make another choice, or ask someone the workflow lets make this one."
        )
    );
    assert_eq!(text(&files, SIDECAR).unwrap(), record);
}

#[test]
fn a_choice_made_before_the_text_changed_is_none_now() {
    let files = project(&twice());
    let host = hosted(
        server(config(""), &files, &Arc::new(Sent::default())),
        person("bo", &["admin"]),
    );
    let before = choice(&host, 1);
    let path = Below::new("lang/nl.json").unwrap();
    let changed = b"{\n    \"Hello\": \"Hoi\"\n}\n".to_vec();
    answered(files.write(&path, changed, Kept::SHARED))
        .unwrap()
        .unwrap();
    assert_eq!(settle(&host, &before), moved_since());
    assert_eq!(text(&files, SIDECAR).unwrap(), twice());
}

#[test]
fn a_conflict_is_a_reviewer_s_to_settle_and_written_over_by_nobody() {
    let files = project(&twice());
    let translator = hosted(
        server(config(""), &files, &Arc::new(Sent::default())),
        person("ana", &["translator"]),
    );
    assert_eq!(
        settle(&translator, &choice(&translator, 1)),
        problem(
            403,
            15,
            "Not a reviewer of the language",
            "A conflict in `nl` is settled by a reviewer of it.",
            UNDONE,
            "Ask a reviewer of the language to settle it."
        )
    );
    assert_eq!(text(&files, SIDECAR).unwrap(), twice());
    // A record that cannot be written is said, and kept as it was.
    let mut unwritable = server(config(""), &files, &Arc::new(Sent::default()));
    unwritable.files = Arc::new(Unwritable(Arc::clone(&files), SIDECAR));
    let unwritable = hosted(unwritable, person("bo", &["admin"]));
    assert_eq!(
        settle(&unwritable, &choice(&unwritable, 0)),
        problem(
            500,
            5,
            "A file could not be written",
            "The record of `lang/nl.json` could not be read or written.",
            "Nothing was written: the record is as it was.",
            "Make the record readable and writable, and settle it again."
        )
    );
    assert_eq!(text(&files, SIDECAR).unwrap(), twice());
}

/// Files in which someone settles `Hello` themselves, once its record was
/// read for its conflict and before it is written.
struct Settling(Arc<FakeFiles>, std::sync::atomic::AtomicBool);

impl Files for Settling {
    fn read(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        let read = answered(self.0.read(path, most)).unwrap();
        if path.as_str() == SIDECAR && !self.1.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let settled = b"{\"key\":\"Hello\",\"state\":\"approved\",\"by\":\"person:cy\"}\n";
            answered(self.0.write(path, settled.to_vec(), Kept::SHARED))
                .unwrap()
                .unwrap();
        }
        std::future::ready(read)
    }

    fn write(
        &self,
        path: &Below,
        contents: Vec<u8>,
        kept: Kept,
    ) -> impl Future<Output = Result<(), FilesError>> + Send {
        self.0.write(path, contents, kept)
    }

    fn remove(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
        self.0.remove(path)
    }

    other_calls_of!(0);
}

#[test]
fn a_record_that_moved_since_its_conflict_was_read_is_not_written_over() {
    let files = project(&twice());
    let host = |server| hosted(server, person("bo", &["admin"]));
    let plain = server(config(""), &files, &Arc::new(Sent::default()));
    let before = choice(&host(plain), 0);
    let mut settling = server(config(""), &files, &Arc::new(Sent::default()));
    settling.files = Arc::new(Settling(
        Arc::clone(&files),
        std::sync::atomic::AtomicBool::default(),
    ));
    assert_eq!(settle(&host(settling), &before), moved_since());
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        "{\"key\":\"Hello\",\"state\":\"approved\",\"by\":\"person:cy\"}\n"
    );
}

#[test]
fn of_two_keys_in_conflict_in_one_catalog_the_one_named_is_settled() {
    let hello = twice();
    let bye = hello.replace("Hello", "Bye");
    let files = files(&[
        ("lang/en.json", ENGLISH),
        (
            "lang/nl.json",
            "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Doei\"\n}\n",
        ),
        (SIDECAR, &format!("{bye}{hello}")),
    ]);
    let host = hosted(
        server(config(""), &files, &Arc::new(Sent::default())),
        person("bo", &["admin"]),
    );
    let listed = conflicts(&host);
    let last = &listed[1];
    assert_eq!(
        (&listed[0]["key"], &last["key"]),
        (&"Bye".into(), &"Hello".into())
    );
    let id = last["choices"][0]["id"].as_str().unwrap();
    let (status, body) = settle(&host, id);
    assert_eq!(status, StatusCode::OK, "{body}");
    let left = conflicts(&host);
    assert_eq!(
        (left.as_array().unwrap().len(), &left[0]["key"]),
        (1, &"Bye".into())
    );
}

const PO: &str = "[[catalog]]\nformat = \"po\"\npath = \"po/{locale}.po\"\n";

#[test]
fn a_record_that_disagrees_with_its_file_follows_the_file() {
    let record = r#"{"key":"Hello","state":"approved","by":"person:ana"}"#;
    let files = files(&[
        ("po/en.po", "msgid \"Hello\"\nmsgstr \"Hello\"\n"),
        ("po/nl.po", "#, fuzzy\nmsgid \"Hello\"\nmsgstr \"Hallo\"\n"),
        (".reef/state/nl/po/nl.po.jsonl", &format!("{record}\n")),
    ]);
    let host = hosted(
        server(config(PO), &files, &Arc::new(Sent::default())),
        person("bo", &["reviewer"]),
    );
    let id = choice(&host, 0);
    assert_eq!(
        conflicts(&host),
        serde_json::json!([{
            "path": "po/nl.po",
            "key": "Hello",
            "what": "the file says `Hello` is `machine`, and the record `approved`; choose where it stands",
            "choices": [{"id": id, "state": "machine", "by": null, "at": null, "current": true, "file": true}],
        }])
    );
    assert_eq!(
        settle_in(&host, "po/nl.po", &id),
        (StatusCode::OK, r#"{"state":"machine"}"#.to_owned())
    );
    // Who chose it moved it; its record knew no text, so nobody known wrote
    // the one there.
    let source = reef_model::Fingerprint::of_message(&reef_model::Message::new(
        reef_model::Syntax::Plain,
        "Hello",
    ));
    assert_eq!(
        text(&files, ".reef/state/nl/po/nl.po.jsonl").unwrap(),
        format!(
            "{{\"key\":\"Hello\",\"state\":\"machine\",\"fingerprint\":\"{source}\",\"by\":\"person:bo\",\"author\":\"unknown\",\"text\":\"{}\",\"at\":\"{NOW}\"}}\n",
            print("Hallo")
        )
    );
}

#[test]
fn a_choice_names_whoever_made_it_where_the_sign_in_knows_their_name() {
    let of = |state: &str, by: &str| format!(r#"{{"key":"Hello","state":"{state}","by":"{by}"}}"#);
    let sidecar = format!(
        "{}\n{}\n",
        of("machine", "person:invite-2"),
        of("reviewed", "person:invite-1")
    );
    let files = project(&sidecar);
    let mut server = server(config(""), &files, &Arc::new(Sent::default()));
    server.names = Some(Arc::new(|_| {
        Box::pin(std::future::ready(
            [("invite-1".to_owned(), "Eve".to_owned())].into(),
        ))
    }));
    let listed = conflicts(&hosted(server, person("bo", &["reviewer"])));
    let choices = listed[0]["choices"].as_array().unwrap();
    let named: Vec<_> = choices
        .iter()
        .map(|choice| (choice["by"].as_str().unwrap(), choice["name"].as_str()))
        .collect();
    assert_eq!(
        named,
        [("person:invite-2", None), ("person:invite-1", Some("Eve"))]
    );
}
