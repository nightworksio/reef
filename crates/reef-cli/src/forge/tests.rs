use std::pin::pin;
use std::task::{Context, Poll, Waker};

use lunarlight_http::{Headers, Method, Response};
use lunarlight_testkit::{FakeSecrets, ScriptedHttp};

use super::*;

pub(super) fn now<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(answer) => answer,
        Poll::Pending => panic!("a future of these tests answers at once"),
    }
}

pub(super) const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
pub(super) const API: &str = "https://api.github.com/repos/acme/app";

fn environment(more: &[(&str, &str)]) -> Environment {
    let mut vars: Vec<(&str, &str)> = vec![
        ("GITHUB_REPOSITORY", "acme/app"),
        ("GITHUB_SHA", SHA),
        ("GITHUB_REF_NAME", "main"),
    ];
    vars.extend(more);
    Environment {
        vars: vars
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
    }
}

fn secrets() -> FakeSecrets {
    FakeSecrets::default().with("GITHUB_TOKEN", "ghs_job_token_of_the_run")
}

pub(super) fn upstream() -> Upstream {
    now(Upstream::of(&environment(&[]), &secrets())).unwrap()
}

pub(super) fn answer(status: u16, body: &str) -> Response {
    Response::new(status, Headers::new(), body)
}

fn written(path: &str, before: Option<&str>, after: &str) -> Written {
    Written {
        path: path.to_owned(),
        before: before.map(|text| text.as_bytes().to_vec()),
        after: after.as_bytes().to_vec(),
    }
}

/// What GitHub's contents API answers for a file of `text`, which is `{}`
/// or `{"b": "B"}`, at `sha`.
pub(super) fn content(text: &str, sha: &str) -> String {
    let encoded = if text == "{}" {
        "e30="
    } else {
        "eyJiIjogIkIifQ=="
    };
    format!(
        r#"{{"type":"file","sha":"{sha}","size":{},"content":"{encoded}","encoding":"base64"}}"#,
        text.len()
    )
}

const MADE: &str = r#"{"ref":"refs/heads/reef/translate-0123456789ab","object":{"sha":"0123456789abcdef0123456789abcdef01234567"}}"#;
const GRAPHQL: &str = "https://api.github.com/graphql";
/// The repository, with the branch where its files were read, and then the
/// branch moved from there alone.
const STANDS: &str = r#"{"data":{"repository":{"id":"R1","ref":{"target":{"oid":"h1"}}}}}"#;
const MOVED: &str = r#"{"data":{"updateRefs":{"clientMutationId":null}}}"#;
const BRANCH: &str = r#"{"name":"reef/translate-0123456789ab","commit":{"sha":"h1","commit":{"tree":{"sha":"t1"}}}}"#;

/// The forge answering a branch made, `de.json` read on it, and the commit
/// of it and `nl.json`.
fn committing() -> ScriptedHttp {
    let branch = "reef/translate-0123456789ab";
    ScriptedHttp::default()
        .answering(Method::Post, format!("{API}/git/refs"), answer(201, MADE))
        .answering(
            Method::Get,
            format!("{API}/contents/de.json?ref={}", branch.replace('/', "%2F")),
            answer(200, &content("{}", "r1")),
        )
        .answering(
            Method::Get,
            format!("{API}/branches/{}", branch.replace('/', "%2F")),
            answer(200, BRANCH),
        )
        .answering(
            Method::Get,
            format!("{API}/contents/de.json?ref=h1"),
            answer(200, &content("{}", "r1")),
        )
        .answering(
            Method::Get,
            format!("{API}/contents/nl.json?ref=h1"),
            answer(404, ""),
        )
        .answering(
            Method::Post,
            format!("{API}/git/blobs"),
            answer(201, r#"{"sha":"b1"}"#),
        )
        .answering(
            Method::Post,
            format!("{API}/git/blobs"),
            answer(201, r#"{"sha":"b2"}"#),
        )
        .answering(
            Method::Post,
            format!("{API}/git/trees"),
            answer(201, r#"{"sha":"t2"}"#),
        )
        .answering(
            Method::Post,
            format!("{API}/git/commits"),
            answer(201, r#"{"sha":"c2"}"#),
        )
        .answering(Method::Post, GRAPHQL, answer(200, STANDS))
        .answering(Method::Post, GRAPHQL, answer(200, MOVED))
}

fn files() -> Vec<Written> {
    vec![
        written("de.json", Some("{}"), "{\"a\": \"A\"}"),
        written("nl.json", None, "{\"a\": \"A\"}"),
    ]
}

const PULL: &str = r#"{"number":7,"title":"Translations from Reef","body":"x","html_url":"https://github.com/acme/app/pull/7","state":"open","created_at":"2026-12-22T10:00:00Z"}"#;

#[test]
fn what_was_translated_is_committed_to_a_new_branch_and_opened_as_a_pull_request() {
    let upstream = upstream();
    let branch = upstream.branch();
    assert_eq!(branch, "reef/translate-0123456789ab");
    let http = committing();
    let delivered =
        now(upstream.deliver(&http, &files(), (&branch, &Earlier::default()), None, None));
    assert_eq!(
        delivered,
        Delivered::Branch {
            branch: branch.clone(),
            pull: None
        }
    );
    http.finish().unwrap();

    let http = committing().answering(Method::Post, format!("{API}/pulls"), answer(201, PULL));
    let body = Some("Translated".to_owned());
    let delivered =
        now(upstream.deliver(&http, &files(), (&branch, &Earlier::default()), None, body));
    assert_eq!(
        delivered,
        Delivered::Branch {
            branch,
            pull: Some("https://github.com/acme/app/pull/7".to_owned())
        }
    );
    http.finish().unwrap();
    let sent = http.sent();
    let opened = sent.last().unwrap();
    let opened = String::from_utf8(opened.body.clone()).unwrap();
    assert!(opened.contains(r#""base":"main""#), "{opened}");
    assert!(
        opened.contains(r#""body":"Translated\n\n<!-- reef-translate -->""#),
        "{opened}"
    );
}

#[test]
fn nothing_is_committed_where_nothing_changed() {
    let http = ScriptedHttp::default();
    let delivered =
        now(upstream().deliver(&http, &[], ("reef/x", &Earlier::default()), None, None));
    assert_eq!(delivered, Delivered::Nothing);
    http.finish().unwrap();
}

#[test]
fn a_branch_that_cannot_be_made_is_said() {
    let http = ScriptedHttp::default().answering(
        Method::Post,
        format!("{API}/git/refs"),
        answer(
            403,
            r#"{"message":"Resource not accessible by integration"}"#,
        ),
    );
    let new = ("reef/x", &Earlier::default());
    let Delivered::Undelivered(why) = now(upstream().deliver(&http, &files(), new, None, None))
    else {
        panic!("it was delivered");
    };
    http.finish().unwrap();
    assert!(
        why.starts_with("the branch `reef/x` cannot be made: "),
        "{why}"
    );
}

/// The commit of a new `nl.json` to a branch that is there.
fn adding() -> ScriptedHttp {
    ScriptedHttp::default().answering(
        Method::Put,
        format!("{API}/contents/nl.json"),
        answer(201, r#"{"content":{"sha":"b1"},"commit":{"sha":"c2"}}"#),
    )
}

#[test]
fn a_pull_request_that_is_there_is_added_to_and_given_its_new_text() {
    let created = [written("nl.json", None, "{}")];
    let url = "https://github.com/acme/app/pull/7";
    let earlier = Earlier {
        there: true,
        pull: Some((7, url.to_owned())),
        ..Earlier::default()
    };
    let on = ("reef/x", &earlier);
    let came = Delivered::Branch {
        branch: "reef/x".to_owned(),
        pull: Some(url.to_owned()),
    };
    // Its text is left as it is where none is asked for.
    let http = adding();
    let delivered = now(upstream().deliver(&http, &created, on, None, None));
    http.finish().unwrap();
    assert_eq!(delivered, came);

    let http = adding().answering(Method::Patch, format!("{API}/pulls/7"), answer(200, PULL));
    let text = Some("Translated".to_owned());
    let delivered = now(upstream().deliver(&http, &created, on, None, text.clone()));
    http.finish().unwrap();
    assert_eq!(delivered, came);
    let sent = String::from_utf8(http.sent().last().unwrap().body.clone()).unwrap();
    assert_eq!(sent, r#"{"body":"Translated\n\n<!-- reef-translate -->"}"#);

    let http = adding().answering(Method::Patch, format!("{API}/pulls/7"), answer(403, "{}"));
    let delivered = now(upstream().deliver(&http, &created, on, None, text));
    http.finish().unwrap();
    assert!(
        matches!(&delivered, Delivered::Undelivered(why)
            if why.starts_with(&format!("the pull request {url} cannot be given its text: "))),
        "{delivered:?}"
    );
}

#[test]
fn a_file_the_branch_holds_otherwise_is_not_overwritten() {
    let made = ScriptedHttp::default().answering(
        Method::Post,
        format!("{API}/git/refs"),
        answer(201, MADE),
    );
    let http = made.answering(
        Method::Get,
        format!("{API}/contents/de.json?ref=reef%2Fx"),
        answer(200, &content("{\"b\": \"B\"}", "r1")),
    );
    let Delivered::Undelivered(why) =
        now(upstream().deliver(&http, &files(), ("reef/x", &Earlier::default()), None, None))
    else {
        panic!("it was delivered");
    };
    http.finish().unwrap();
    assert_eq!(
        why,
        "de.json on `reef/x` is not what the run read, and is left as it is; commit what the \
         checkout changed first, or run again"
    );
    let http = ScriptedHttp::default()
        .answering(Method::Post, format!("{API}/git/refs"), answer(201, MADE))
        .answering(
            Method::Get,
            format!("{API}/contents/de.json?ref=reef%2Fx"),
            answer(500, ""),
        );
    let Delivered::Undelivered(why) =
        now(upstream().deliver(&http, &files(), ("reef/x", &Earlier::default()), None, None))
    else {
        panic!("it was delivered");
    };
    http.finish().unwrap();
    assert!(
        why.starts_with("de.json cannot be read on `reef/x`: "),
        "{why}"
    );
}

#[test]
fn what_the_forge_refuses_is_said() {
    let upstream = upstream();
    // A name git gives no branch.
    let none = ScriptedHttp::default();
    let delivered =
        now(upstream.deliver(&none, &files(), ("a..b", &Earlier::default()), None, None));
    none.finish().unwrap();
    assert!(
        matches!(&delivered, Delivered::Undelivered(why) if why.starts_with("the branch `a..b`: "))
    );
    // A path no forge takes.
    let bad = [written("a//b", Some(""), "x")];
    let http = ScriptedHttp::default().answering(
        Method::Post,
        format!("{API}/git/refs"),
        answer(201, MADE),
    );
    let delivered = now(upstream.deliver(&http, &bad, ("reef/x", &Earlier::default()), None, None));
    http.finish().unwrap();
    assert!(
        matches!(&delivered, Delivered::Undelivered(why) if why.starts_with("a//b: ")),
        "{delivered:?}"
    );
    let bad = [written("x//y", None, "x")];
    let http = ScriptedHttp::default().answering(
        Method::Post,
        format!("{API}/git/refs"),
        answer(201, MADE),
    );
    let delivered = now(upstream.deliver(&http, &bad, ("reef/x", &Earlier::default()), None, None));
    http.finish().unwrap();
    assert!(
        matches!(&delivered, Delivered::Undelivered(_)),
        "{delivered:?}"
    );
    // The commit refused.
    let http = ScriptedHttp::default()
        .answering(Method::Post, format!("{API}/git/refs"), answer(201, MADE))
        .answering(
            Method::Put,
            format!("{API}/contents/nl.json"),
            answer(404, ""),
        );
    let created = [written("nl.json", None, "{}")];
    let delivered =
        now(upstream.deliver(&http, &created, ("reef/x", &Earlier::default()), None, None));
    http.finish().unwrap();
    assert!(
        matches!(&delivered, Delivered::Undelivered(why) if why.starts_with("the commit to `reef/x`: ")),
        "{delivered:?}"
    );
    // The pull request refused, and one with no branch to go into.
    let committed = || {
        ScriptedHttp::default()
            .answering(Method::Post, format!("{API}/git/refs"), answer(201, MADE))
            .answering(
                Method::Put,
                format!("{API}/contents/nl.json"),
                answer(201, r#"{"content":{"sha":"b1"},"commit":{"sha":"c2"}}"#),
            )
    };
    let http = committed().answering(
        Method::Post,
        format!("{API}/pulls"),
        answer(422, r#"{"message":"A pull request already exists"}"#),
    );
    let delivered = now(upstream.deliver(
        &http,
        &created,
        ("reef/x", &Earlier::default()),
        Some("next"),
        Some("x".to_owned()),
    ));
    http.finish().unwrap();
    assert!(
        matches!(&delivered, Delivered::Undelivered(why) if why.starts_with("the pull request of `reef/x` into `next`: ")),
        "{delivered:?}"
    );
}

#[test]
fn a_pull_request_needs_a_branch_to_go_into() {
    let upstream = upstream();
    let created = [written("nl.json", None, "{}")];
    let committed = || {
        ScriptedHttp::default()
            .answering(Method::Post, format!("{API}/git/refs"), answer(201, MADE))
            .answering(
                Method::Put,
                format!("{API}/contents/nl.json"),
                answer(201, r#"{"content":{"sha":"b1"},"commit":{"sha":"c2"}}"#),
            )
    };
    let detached = now(Upstream::of(
        &Environment {
            vars: environment(&[])
                .vars
                .into_iter()
                .filter(|(name, _)| name != "GITHUB_REF_NAME")
                .collect(),
        },
        &secrets(),
    ))
    .unwrap();
    let http = committed();
    let delivered = now(detached.deliver(
        &http,
        &created,
        ("reef/x", &Earlier::default()),
        None,
        Some("x".to_owned()),
    ));
    http.finish().unwrap();
    assert_eq!(
        delivered,
        Delivered::Undelivered(
            "no branch to merge into: GITHUB_REF_NAME is not set; name one with `--base`"
                .to_owned()
        )
    );
    let http = committed();
    let delivered = now(upstream.deliver(
        &http,
        &created,
        ("reef/x", &Earlier::default()),
        Some(""),
        Some(String::new()),
    ));
    http.finish().unwrap();
    assert!(
        matches!(&delivered, Delivered::Undelivered(_)),
        "{delivered:?}"
    );
}

#[test]
fn the_action_says_where_it_runs() {
    let upstream = upstream();
    assert_eq!(upstream.token().expose(), "ghs_job_token_of_the_run");
    let short = now(Upstream::of(
        &environment(&[("GITHUB_SHA", "abc")]),
        &secrets(),
    ))
    .unwrap();
    assert_eq!(short.branch(), "reef/translate-abc");
    for (missing, said) in [
        ("GITHUB_REPOSITORY", "GITHUB_REPOSITORY is not set; "),
        ("GITHUB_SHA", "GITHUB_SHA is not set; "),
    ] {
        let vars = environment(&[])
            .vars
            .into_iter()
            .filter(|(name, _)| name != missing);
        let error = now(Upstream::of(
            &Environment {
                vars: vars.collect(),
            },
            &secrets(),
        ))
        .unwrap_err();
        assert!(error.starts_with(said), "{error}");
    }
    let error = now(Upstream::of(&environment(&[]), &FakeSecrets::default())).unwrap_err();
    assert!(error.starts_with("GITHUB_TOKEN: "), "{error}");
    let plain = environment(&[("GITHUB_API_URL", "http://forge.example")]);
    let error = now(Upstream::of(&plain, &secrets())).unwrap_err();
    assert!(
        error.starts_with("the repository `acme/app` at http://forge.example: "),
        "{error}"
    );
    let server = environment(&[("GITHUB_API_URL", "https://forge.example/api/v3")]);
    assert!(now(Upstream::of(&server, &secrets())).is_ok());
}
