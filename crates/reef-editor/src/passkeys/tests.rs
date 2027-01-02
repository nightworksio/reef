use super::*;
use crate::api::{Answer, Somebody};

fn trouble(status: u16, body: &str) -> Trouble {
    let body = body.to_owned();
    Answer { status, body }.done().unwrap_err()
}

#[test]
fn whoever_is_told_they_may_add_one_has_a_page_of_them() {
    let signed = |more: &str| {
        let body = format!(r#"{{"id":"cy","roles":[],"locales":{{}}{more}}}"#);
        Who::Signed(serde_json::from_str::<Box<Somebody>>(&body).unwrap())
    };
    assert_eq!(Without::of(&signed(r#","passkeys":true"#)), None);
    assert_eq!(Without::of(&signed("")), Some(Without::Unoffered));
    assert_eq!(Without::of(&Who::Here), Some(Without::Here));
}

#[test]
fn what_the_browser_answers_is_sent_as_it_is() {
    let made = json!({ "id": "a", "response": {} });
    let asked = |request: Request| (format!("{request:?}"), request.body.unwrap_or_default());
    let said = |line: &str, body: &str| (line.to_owned(), body.to_owned());
    assert_eq!(asked(Request::passkeys()), said("GET /api/passkeys", ""));
    assert_eq!(
        asked(Request::add_passkey("Laptop")),
        said("POST /api/passkeys", r#"{"name":"Laptop"}"#)
    );
    assert_eq!(
        asked(Request::keep_passkey("Laptop", &made)),
        said(
            "POST /api/passkeys/keep",
            r#"{"name":"Laptop","response":{"id":"a","response":{}}}"#
        )
    );
    assert_eq!(
        asked(Request::drop_passkey("a")),
        said("POST /api/passkeys/remove", r#"{"id":"a"}"#)
    );
    assert_eq!(asked(Request::passkey()), said("POST /auth/passkey", "{}"));
    assert_eq!(
        asked(Request::open_passkey(&made)),
        said("POST /auth/passkey/open", r#"{"id":"a","response":{}}"#)
    );
}

#[test]
fn a_passkey_reads_whether_or_not_it_was_used() {
    let read = |more: &str| -> Passkey {
        let body = format!(r#"{{"id":"a","name":"Key","added":5,"synced":false{more}}}"#);
        serde_json::from_str(&body).unwrap()
    };
    assert_eq!(read("").used, None);
    assert_eq!(read(r#","used":7"#).used, Some(7));
}

#[test]
fn why_a_browser_has_none_is_said_with_what_to_do() {
    for (name, why, part) in [
        ("NotAllowedError", Declined::Stopped, "took too long"),
        ("AbortError", Declined::Stopped, "Try again"),
        ("InvalidStateError", Declined::Already, "already"),
        ("SecurityError", Declined::Unable, "another browser"),
        ("", Declined::Unable, "sign in another way"),
    ] {
        assert_eq!(Declined::named(name), why, "{name}");
        let trouble = why.trouble();
        assert!(
            format!("{} {}", trouble.what, trouble.todo).contains(part),
            "{name}"
        );
    }
}

#[test]
fn a_refusal_that_says_little_is_said_with_what_to_do() {
    // Nobody is sent to another tab to sign in from the page they sign in on.
    let nobody = trouble(401, r#"{"detail":"a","code":"REEF-AUTH-1"}"#);
    assert!(nobody.signed_out);
    let said = unopened(nobody);
    assert_eq!(said.what, "This passkey signs nobody in here.");
    assert!(!said.signed_out);
    assert_eq!(unopened(trouble(400, "{}")).todo, "Try again.");
    let other = trouble(503, r#"{"detail":"a","todo":"b"}"#);
    assert_eq!(unopened(other.clone()), other);
    assert_eq!(unadded(other.clone()), other);
    let bare = unadded(trouble(401, r#"{"detail":"a"}"#));
    assert_eq!(
        (bare.what.as_str(), bare.todo.as_str()),
        ("a", "Add it again.")
    );
}
