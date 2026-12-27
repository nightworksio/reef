use std::sync::Arc;

use http::{Method, StatusCode};
use lunarlight_crypto_rustcrypto::RustCrypto;
use lunarlight_json::{Options, parse_unique};
use lunarlight_moth::{TestHost, Webhook};
use lunarlight_queue::Message;
use lunarlight_secret::Secret;
use lunarlight_testkit::FakeClock;
use lunarlight_webhook::{Keys, vendors};

use super::Pushed;
use crate::Server;
use crate::testing::{ENGLISH, NOW, Sent, ask, config, files, host, server};

const SECRET: &str = "an invented signing secret";

const PUSH: &str =
    r#"{"ref":"refs/heads/main","after":"0123abcd","repository":{"full_name":"acme/app"}}"#;
const PUSH_SIGNED: &str = "sha256=9608aec106129831518860a50ce5fe55bc62cceac3877919c52fafdf7df8ddac";
/// The id of [`PUSH`]'s delivery, as its check proves it: a push delivered
/// again is the same delivery, and its run is queued once.
const DELIVERY: &str = "github:01f58da69a0efd22b3559316a982c6d43ada2959b670a6ea21288f6ac4f0383a";
const PING: &str = r#"{"zen":"Keep it logically awesome."}"#;
const PING_SIGNED: &str = "sha256=21f7054653edf51f3543cfa21d840341ac80dcbaa061e42af366339586eab848";
const UNREAD: &str = r#"{"ref":1}"#;
const UNREAD_SIGNED: &str =
    "sha256=159c9550b814965b0419674d640e0d6cecc864ac7f9e5104a6336df9d9ce7c12";
/// `reef serve`'s API, with GitHub's hook, sending to `sent`.
fn serve(sent: &Arc<Sent>) -> TestHost<Server> {
    let files = files(&[("lang/en.json", ENGLISH)]);
    let hook = Webhook::new(
        vendors::GITHUB,
        Keys::from(Secret::new(SECRET)),
        RustCrypto::verifying(),
        FakeClock::at(NOW.parse().unwrap()),
    );
    host(crate::app(server(config(""), &files, sent), Some(hook)).unwrap())
}

/// GitHub's delivery of `event`, `body` signed as `signature`.
fn deliver(
    host: &TestHost<Server>,
    event: &str,
    body: &str,
    signature: &str,
) -> (StatusCode, String) {
    let headers = [
        ("x-github-event", event),
        ("x-hub-signature-256", signature),
    ];
    ask(host, Method::POST, "/hooks/github", body, &headers)
}

#[test]
fn a_push_queues_its_run_and_runs_nothing_itself() {
    let sent = Arc::new(Sent::default());
    let host = serve(&sent);
    assert_eq!(
        deliver(&host, "push", PUSH, PUSH_SIGNED),
        (
            StatusCode::ACCEPTED,
            format!(r#"{{"queued":"{DELIVERY}"}}"#)
        )
    );
    assert_eq!(
        *sent.sent.lock().unwrap(),
        [(
            "pushes".to_owned(),
            DELIVERY.to_owned(),
            r#"{"commit":"0123abcd","reference":"refs/heads/main","repository":"acme/app"}"#
                .to_owned()
        )]
    );
}

#[test]
fn another_event_is_answered_and_left() {
    let sent = Arc::new(Sent::default());
    let host = serve(&sent);
    assert_eq!(
        deliver(&host, "ping", PING, PING_SIGNED),
        (StatusCode::OK, r#"{"ignored":"ping"}"#.to_owned())
    );
    assert_eq!(
        deliver(&host, "", PING, PING_SIGNED),
        (StatusCode::OK, r#"{"ignored":""}"#.to_owned())
    );
    assert_eq!(*sent.sent.lock().unwrap(), []);
}

#[test]
fn a_delivery_that_is_not_signed_reaches_no_handler() {
    let sent = Arc::new(Sent::default());
    let host = serve(&sent);
    let forged = format!("sha256={}", "00".repeat(32));
    assert_eq!(
        deliver(&host, "push", PUSH, &forged),
        (
            StatusCode::FORBIDDEN,
            r#"{"type":"about:blank","title":"Forbidden","status":403,"detail":"the request is not a delivery the route's webhook verifies","kind":"unverified","message":{"title":{"id":"moth.title.forbidden","arguments":{}},"detail":{"id":"moth.refused.unverified","arguments":{}}}}"#
                .to_owned()
        )
    );
    assert_eq!(*sent.sent.lock().unwrap(), []);
}

/// The problem document of the hook's code `n`.
fn problem(
    status: u16,
    n: u8,
    title: &str,
    detail: &str,
    means: &str,
    todo: &str,
) -> (StatusCode, String) {
    (
        StatusCode::from_u16(status).unwrap(),
        format!(
            r#"{{"type":"https://github.com/nightworksio/reef/blob/main/.docs/spec/server.md#reef-server-{n}","title":"{title}","status":{status},"detail":"{detail}","code":"REEF-SERVER-{n}","means":"{means}","todo":"{todo}","severity":"error"}}"#
        ),
    )
}

#[test]
fn a_push_that_does_not_read_or_is_not_taken_is_a_problem() {
    let sent = Arc::new(Sent::default());
    let host = serve(&sent);
    let unpushed = |detail: &str| {
        problem(
            400,
            7,
            "The push does not read",
            detail,
            "The push is not translated.",
            "Send the push as the forge sends one.",
        )
    };
    assert_eq!(
        deliver(&host, "push", UNREAD, UNREAD_SIGNED),
        unpushed(
            "The push does not read: invalid type: integer `1`, expected a string at line 1 column 8."
        )
    );
    let down = Arc::new(Sent {
        refused: true,
        ..Sent::default()
    });
    let host = serve(&down);
    assert_eq!(
        deliver(&host, "push", PUSH, PUSH_SIGNED),
        problem(
            503,
            6,
            "The run could not be queued",
            "The queue did not take the run of a push.",
            "The push is not translated.",
            "Deliver the push again from the forge's settings of the hook.",
        )
    );
}

/// `value` as compact JSON, whatever the lifetime of what it borrows.
fn compact(value: &lunarlight_json::New<'_>) -> String {
    value.compact()
}

#[test]
fn a_push_is_read_back_as_it_was_written() {
    let pushed = Pushed {
        repository: "acme/app".to_owned(),
        reference: "refs/heads/main".to_owned(),
        commit: "0123abcd".to_owned(),
    };
    let text = pushed.json(compact);
    let document = parse_unique(&text, &Options::default()).unwrap();
    assert_eq!(Pushed::read(document.root()), Ok(pushed));
    let document = parse_unique(r#"{"repository":"acme/app"}"#, &Options::default()).unwrap();
    let unfit = Pushed::read(document.root()).unwrap_err();
    assert_eq!(
        unfit.to_string(),
        "the value is not a message its queue takes: it has no reference"
    );
}
