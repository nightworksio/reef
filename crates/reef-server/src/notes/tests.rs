use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use http::{Method, StatusCode};
use lunarlight_moth::TestHost;
use lunarlight_store::{Kv, Pair, Stamped, StoreError, Versionstamp};
use lunarlight_testkit::{FakeKv, answered};
use reef_store::{Notes, Space};
use reef_workflow::Person;

use crate::testing::{
    As, DUTCH, ENGLISH, NOW, Sent, UNDONE, ask, config, files, host, person, problem, seen, server,
};
use crate::{Server, Store};

/// The project's server, keeping its notes in `kv` where there is one.
fn served(kv: Option<&Arc<FakeKv>>) -> Server {
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let mut server = server(config(""), &files, &Arc::new(Sent::default()));
    server.notes = kv.map(|kv| Notes::new(Arc::clone(kv) as Store, Space::new("app")));
    server
}

fn hosted(server: Server, who: Person) -> TestHost<Server> {
    host(crate::app(server, None).unwrap().before(As(who)))
}

const HELLO: &str = "locale=nl&path=lang/nl.json&key=Hello";

#[test]
fn what_is_said_of_a_message_is_kept_by_whoever_said_it() {
    let kv = Arc::new(FakeKv::default());
    let host = hosted(served(Some(&kv)), person("ana", &[]));
    let said = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","text":"Too formal?"}"#;
    let comment = format!(r#"{{"by":"ana","at":"{NOW}","text":"Too formal?"}}"#);
    let (status, body) = ask(&host, Method::POST, "/api/message/comments", said, &[]);
    assert_eq!(
        (status, body),
        (StatusCode::CREATED, format!("[{comment}]"))
    );
    let (status, body) = ask(&host, Method::POST, "/api/message/comments", said, &[]);
    assert_eq!(
        (status, body),
        (StatusCode::CREATED, format!("[{comment},{comment}]"))
    );
    let uri = format!("/api/message/comments?{HELLO}");
    let (status, body) = ask(&host, Method::GET, &uri, "", &[]);
    assert_eq!(
        (status, body),
        (StatusCode::OK, format!("[{comment},{comment}]"))
    );
    let blank = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","text":"  "}"#;
    assert_eq!(
        ask(&host, Method::POST, "/api/message/comments", blank, &[]),
        problem(
            400,
            13,
            "Nothing said",
            "The comment says nothing.",
            UNDONE,
            "Write what you have to say of the message."
        )
    );
    for elsewhere in [
        "locale=nl&path=lang/nl.json&key=Nope",
        "locale=nl&path=lang/de.json&key=Hello",
        "locale=fr&path=lang/nl.json&key=Hello",
    ] {
        let (status, _) = ask(
            &host,
            Method::GET,
            &format!("/api/message/comments?{elsewhere}"),
            "",
            &[],
        );
        assert_eq!(status, StatusCode::NOT_FOUND, "{elsewhere}");
    }
}

#[test]
fn what_is_done_to_a_message_is_its_history() {
    let kv = Arc::new(FakeKv::default());
    let host = hosted(served(Some(&kv)), person("ana", &["admin"]));
    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}]}"#;
    let (status, body) = ask(&host, Method::PUT, "/api/message", &seen(&host, saved), &[]);
    assert_eq!(status, StatusCode::OK, "{body}");
    let moved = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"approved"}"#;
    let (status, body) = ask(
        &host,
        Method::POST,
        "/api/message/move",
        &seen(&host, moved),
        &[],
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    // One that fails the checks is no part of it.
    let failed = r#"{"locale":"nl","path":"lang/nl.json","key":"Paid on :date","texts":[{"when":"","text":"Betaald"}]}"#;
    let (status, _) = ask(
        &host,
        Method::PUT,
        "/api/message",
        &seen(&host, failed),
        &[],
    );
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = ask(
        &host,
        Method::GET,
        &format!("/api/message/history?{HELLO}"),
        "",
        &[],
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        format!(
            r#"[{{"by":"person:ana","at":"{NOW}","state":"reviewed","wrote":true}},{{"by":"person:ana","at":"{NOW}","state":"approved","wrote":false}}]"#
        )
    );
}

#[test]
fn without_a_store_nothing_is_said_or_kept() {
    let host = hosted(served(None), person("ana", &["admin"]));
    let storeless = problem(
        501,
        12,
        "No store",
        "Comments and history are kept in the store, and this server has none.",
        UNDONE,
        "Serve the project where `[store] backend` names a store: the container or a Worker.",
    );
    assert_eq!(
        ask(
            &host,
            Method::GET,
            &format!("/api/message/history?{HELLO}"),
            "",
            &[]
        ),
        storeless
    );
    let said = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","text":"Hm"}"#;
    assert_eq!(
        ask(&host, Method::POST, "/api/message/comments", said, &[]),
        storeless
    );
    // A save is written all the same.
    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}]}"#;
    let (status, _) = ask(&host, Method::PUT, "/api/message", &seen(&host, saved), &[]);
    assert_eq!(status, StatusCode::OK);
}

#[test]
fn a_store_that_fails_is_said_and_what_was_written_stands() {
    let kv = Arc::new(FakeKv::default());
    let space = Space::new("app");
    let sheet = reef_workflow::Sheet {
        path: "lang/nl.json".to_owned(),
        locale: "nl".parse().unwrap(),
    };
    let hello = reef_model::Key::new("Hello");
    for kind in [reef_store::Kind::Comment, reef_store::Kind::History] {
        let key = space.message(kind, &sheet, &hello);
        answered(kv.set_if(&key, b"{}".to_vec(), None))
            .unwrap()
            .unwrap();
    }
    let host = hosted(served(Some(&kv)), person("ana", &["admin"]));
    let unstored = problem(
        503,
        14,
        "The store failed",
        "The store did not answer, or what it holds for the message does not read.",
        UNDONE,
        "Ask again; where it fails again, see to the store.",
    );
    for route in ["comments", "history"] {
        let uri = format!("/api/message/{route}?{HELLO}");
        assert_eq!(ask(&host, Method::GET, &uri, "", &[]), unstored, "{route}");
    }
    let said = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","text":"Hm"}"#;
    assert_eq!(
        ask(&host, Method::POST, "/api/message/comments", said, &[]),
        unstored
    );
    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}]}"#;
    let (status, _) = ask(&host, Method::PUT, "/api/message", &seen(&host, saved), &[]);
    assert_eq!(status, StatusCode::OK);
}

#[test]
fn history_is_of_the_project_s_language_and_of_what_changed() {
    let kv = Arc::new(FakeKv::default());
    let host = hosted(served(Some(&kv)), person("ana", &["admin"]));
    // Saved under another spelling of the language, it is the language's.
    let saved =
        r#"{"locale":"NL","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}]}"#;
    let (status, _) = ask(&host, Method::PUT, "/api/message", &seen(&host, saved), &[]);
    assert_eq!(status, StatusCode::OK);
    // The same text saved again changes nothing, and is no event.
    let (status, _) = ask(&host, Method::PUT, "/api/message", &seen(&host, saved), &[]);
    assert_eq!(status, StatusCode::OK);
    let (_, body) = ask(
        &host,
        Method::GET,
        &format!("/api/message/history?{HELLO}"),
        "",
        &[],
    );
    assert_eq!(
        body,
        format!(r#"[{{"by":"person:ana","at":"{NOW}","state":"reviewed","wrote":true}}]"#)
    );
}

#[test]
fn whoever_did_something_is_named_where_the_sign_in_knows_their_name() {
    let kv = Arc::new(FakeKv::default());
    let mut server = served(Some(&kv));
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let ids = Arc::clone(&asked);
    server.names = Some(Arc::new(move |of| {
        ids.lock().unwrap().push(of);
        Box::pin(std::future::ready(
            [("invite-1".to_owned(), "Eve".to_owned())].into(),
        ))
    }));
    let host = hosted(server, person("invite-1", &["admin"]));
    let comments = format!("/api/message/comments?{HELLO}");
    // Nobody said anything, so nobody is asked for.
    let (_, body) = ask(&host, Method::GET, &comments, "", &[]);
    assert_eq!((body.as_str(), asked.lock().unwrap().len()), ("[]", 0));

    let said = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","text":"Hm"}"#;
    let comment = format!(r#"[{{"by":"invite-1","at":"{NOW}","text":"Hm","name":"Eve"}}]"#);
    let (_, body) = ask(&host, Method::POST, "/api/message/comments", said, &[]);
    assert_eq!(body, comment);
    let (_, body) = ask(&host, Method::GET, &comments, "", &[]);
    assert_eq!(body, comment);

    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}]}"#;
    ask(&host, Method::PUT, "/api/message", &seen(&host, saved), &[]);
    let history = format!("/api/message/history?{HELLO}");
    let (_, body) = ask(&host, Method::GET, &history, "", &[]);
    let event = r#""state":"reviewed","wrote":true,"name":"Eve""#;
    let event = format!(r#"[{{"by":"person:invite-1","at":"{NOW}",{event}}}]"#);
    assert_eq!(body, event);
    // By the id alone, however the record says it.
    let one = std::collections::BTreeSet::from(["invite-1".to_owned()]);
    assert!(asked.lock().unwrap().iter().all(|of| *of == one));
}

/// A store that goes away as it is handed something to keep.
#[derive(Default)]
struct Leaving {
    kv: FakeKv,
    left: AtomicBool,
}

impl Leaving {
    fn there(&self) -> Result<&FakeKv, StoreError> {
        if self.left.load(Ordering::Relaxed) {
            return Err(StoreError::unavailable("no answer"));
        }
        Ok(&self.kv)
    }
}

impl Kv for Leaving {
    async fn get(&self, key: &[String]) -> Result<Option<Stamped>, StoreError> {
        self.there()?.get(key).await
    }

    async fn set_if(
        &self,
        key: &[String],
        value: Vec<u8>,
        expected: Option<Versionstamp>,
    ) -> Result<Option<Versionstamp>, StoreError> {
        self.left.store(true, Ordering::Relaxed);
        self.there()?.set_if(key, value, expected).await
    }

    async fn delete_if(&self, key: &[String], expected: Versionstamp) -> Result<bool, StoreError> {
        self.there()?.delete_if(key, expected).await
    }

    async fn list(&self, prefix: &[String]) -> Result<Vec<Pair>, StoreError> {
        self.there()?.list(prefix).await
    }
}

#[test]
fn a_comment_the_store_may_have_kept_is_not_said_to_be_lost() {
    let mut server = served(None);
    server.notes = Some(Notes::new(Arc::new(Leaving::default()), Space::new("app")));
    let host = hosted(server, person("ana", &["admin"]));
    let said = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","text":"Hm"}"#;
    assert_eq!(
        ask(&host, Method::POST, "/api/message/comments", said, &[]),
        problem(
            503,
            14,
            "The store failed",
            "The store did not say whether it kept the comment.",
            "The comment may be there.",
            "Read the comments again, and send it only where it is not among them.",
        )
    );
}
