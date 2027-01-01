//! What a key opens, and what it does not.

use std::time::Duration;

use http::{Method, Request, StatusCode};
use lunarlight_moth::{App, TestHost};
use lunarlight_rand::Undrawn;
use lunarlight_testkit::answered;
use serde_json::{Value, json};

use super::*;
use crate::Ports;
use crate::testing::{Context, Ground, Host, PEOPLE, config, hosted, over};

const DAY: Duration = Duration::from_hours(24);

/// A project whose assistants are served, with one route that says who a key
/// is of and what it may do.
fn served(ground: &Ground, people: &str) -> Host {
    opening(ground, people, "")
}

/// The same, with the tools `reef.toml` opens and closes by `tools`.
fn opening(ground: &Ground, people: &str, tools: &str) -> Host {
    let more = format!("{people}[mcp]\nhttp = true\n{tools}");
    let gate = Gate::new(&config(&more), ground.ports()).unwrap();
    let app = App::new(Context(gate.csrf()));
    let app = app.get("/probe", |keyed: Keyed| async move {
        let uses = serde_json::to_string(&keyed.uses).unwrap();
        format!("{} {uses}", keyed.person.id)
    });
    let app = gate.guard(app.unwrap()).unwrap();
    Host(answered(TestHost::start(app)).unwrap().unwrap())
}

fn project() -> (Ground, Host) {
    let ground = Ground::new();
    let host = served(&ground, PEOPLE);
    (ground, host)
}

/// What `path` answers whoever carries `key`, and its challenge.
fn with(host: &Host, path: &str, key: &str) -> (StatusCode, String, bool) {
    let request = Request::builder()
        .method(Method::GET)
        .uri(path)
        .header("host", "translate.example")
        .header("authorization", format!("Bearer {key}"));
    let request = request.body(Vec::new()).unwrap();
    let answer = answered(host.0.answer(request)).unwrap();
    let challenged = answer.headers().contains_key("www-authenticate");
    let body = String::from_utf8(answer.body().clone()).unwrap();
    (answer.status(), body, challenged)
}

/// The id and the secret of the key `wanted`, made by `cookie`'s.
fn made(host: &Host, wanted: Value, cookie: &str) -> (String, String) {
    let made = host.ask("/api/keys", Some(wanted), cookie);
    assert_eq!(made.status, 201, "{}", made.body);
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    (text(&made.body["key"]["id"]), text(&made.body["secret"]))
}

#[test]
fn a_key_is_of_whoever_made_it_and_signs_nobody_in() {
    let (ground, host) = project();
    let cy = host.sign_in(&ground, "cy@example.test");
    let wanted = json!({ "name": " Laptop ", "uses": ["add"] });
    let (id, secret) = made(&host, wanted, &cy);
    assert!(secret.starts_with("reef_"));
    let (status, said, _) = with(&host, "/probe", &secret);
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::OK, "cy [\"read\",\"add\"]")
    );
    // It opens nothing of the editor, its own holder's keys among it.
    for path in ["/auth/me", "/api/invites", "/api/keys"] {
        assert_eq!(
            with(&host, path, &secret).0,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
    }
    // Nor does a session open what a key does.
    assert_eq!(host.ask("/probe", None, &cy).status, 401);
    // Its list shows it, and never the key.
    let listed = host.ask("/api/keys", None, &cy).body;
    assert_eq!(listed[0]["id"], json!(id));
    assert_eq!(listed[0]["name"], json!("Laptop"));
    assert_eq!(listed[0]["uses"], json!(["read", "add"]));
    assert_eq!(listed[0]["stands"], json!(true));
    let lasts = listed[0]["expires"].as_i64().unwrap() - listed[0]["created"].as_i64().unwrap();
    assert_eq!(lasts, 90 * 24 * 60 * 60);
    assert!(listed[0]["used"].is_i64());
    assert!(!listed.to_string().contains(&secret));
}

#[test]
fn a_key_may_do_no_more_than_its_maker() {
    let (ground, host) = project();
    let ask = |cookie: &str, wanted: Value| {
        let asked = host.ask("/api/keys", Some(wanted), cookie);
        asked.status.as_u16()
    };
    // Di holds no role, and may read.
    let di = host.sign_in(&ground, "di@example.test");
    let di = di.as_str();
    // An admin holds what a translator does, and one language is enough.
    let others = ["ada@example.test", "bo@example.test", "cy@example.test"];
    let others = others.map(|email| host.sign_in(&ground, email));
    assert_eq!(ask(di, json!({ "name": "a" })), 201);
    for one in ["add", "translate"] {
        let wanted = json!({ "name": "a", "uses": [one] });
        assert!((400..500).contains(&ask(di, wanted.clone())), "{one}");
        for (at, other) in others.iter().enumerate() {
            assert_eq!(ask(other, wanted.clone()), 201, "{at} {one}");
        }
    }
    for wanted in [
        json!({ "name": " " }),
        json!({ "name": "a", "days": 0 }),
        json!({ "name": "a", "days": 366 }),
        json!({ "name": "a", "uses": ["govern"] }),
    ] {
        assert!((400..500).contains(&ask(di, wanted.clone())), "{wanted}");
    }
}

#[test]
fn a_key_opens_nothing_once_its_holder_is_out() {
    let (ground, host) = project();
    let cy = host.sign_in(&ground, "cy@example.test");
    let status = |host: &Host, key: &str| {
        let (status, _, challenged) = with(host, "/probe", key);
        // Whoever is refused is told how to ask, and nobody else.
        assert_eq!(challenged, status != StatusCode::OK, "`{key}`: {status}");
        status.as_u16()
    };
    let (_, first) = made(&host, json!({ "name": "a" }), &cy);
    assert_eq!(status(&host, &first), 200);
    // Whoever is no longer named has no key either.
    let gone = PEOPLE.replace("cy@example.test", "new@example.test");
    assert_eq!(status(&served(&ground, &gone), &first), 401);
    // A sign-out leaves it, as it is what works while nobody is there. One
    // address is mailed a link only so often.
    ground.clock.advance(Duration::from_mins(20));
    let other = host.sign_in(&ground, "cy@example.test");
    assert_eq!(host.ask("/auth/out", Some(json!({})), &other).status, 204);
    assert_eq!(status(&host, &first), 200);
    // One everywhere ends it.
    let out = host.ask("/auth/out/everywhere", Some(json!({})), &cy);
    assert_eq!(out.status, 204);
    assert_eq!(status(&host, &first), 401);

    ground.clock.advance(Duration::from_mins(20));
    let cy = host.sign_in(&ground, "cy@example.test");
    let listed = host.ask("/api/keys", None, &cy).body;
    assert_eq!(listed[0]["stands"], json!(false));
    let (_, short) = made(&host, json!({ "name": "b", "days": 1 }), &cy);
    assert_eq!(status(&host, &short), 200);
    ground.clock.advance(DAY);
    assert_eq!(status(&host, &short), 401);
    for none in ["reef_0", "another"] {
        assert_eq!(status(&host, none), 401, "{none}");
    }
    // One that is not even written as a credential is a request gone wrong.
    assert_eq!(status(&host, ""), 400);
}

#[test]
fn a_key_is_revoked_by_its_holder_alone() {
    let (ground, host) = project();
    let cy = host.sign_in(&ground, "cy@example.test");
    let ada = host.sign_in(&ground, "ada@example.test");
    let (id, secret) = made(&host, json!({ "name": "a" }), &cy);
    let revoke = |cookie: &str| {
        let named = Some(json!({ "id": id }));
        host.ask("/api/keys/revoke", named, cookie).status.as_u16()
    };
    assert_eq!(revoke(""), 401);
    assert_eq!(revoke(&ada), 404);
    assert_eq!(with(&host, "/probe", &secret).0, StatusCode::OK);
    assert_eq!(revoke(&cy), 204);
    assert_eq!(with(&host, "/probe", &secret).0, StatusCode::UNAUTHORIZED);
    assert_eq!(revoke(&cy), 404);
    assert_eq!(host.ask("/api/keys", None, &cy).body, json!([]));
}

#[test]
fn a_key_is_made_soon_after_signing_in_and_from_the_editor() {
    let (ground, host) = project();
    let cy = host.sign_in(&ground, "cy@example.test");
    let wanted = || Some(json!({ "name": "a" }));
    let other = host.from("https://evil.example", "/api/keys", wanted(), &cy);
    assert_eq!(other.status, 403);
    assert_eq!(host.ask("/api/keys", wanted(), "").status, 401);
    ground.clock.advance(Duration::from_mins(11));
    let late = host.ask("/api/keys", wanted(), &cy);
    assert_eq!(late.refused(), (401, "REEF-AUTH-7"));
}

#[test]
fn whoever_is_signed_in_is_told_what_a_key_of_theirs_may_be_for() {
    let ground = Ground::new();
    let told = |tools: &str, email: &str| {
        let host = opening(&ground, PEOPLE, tools);
        let cookie = host.sign_in(&ground, email);
        // One address is mailed a link only so often.
        ground.clock.advance(Duration::from_mins(20));
        host.ask("/auth/me", None, &cookie).body["keys"].clone()
    };
    // Translating is a tool that is off unless the project opens it.
    assert_eq!(
        told("", "cy@example.test"),
        json!({"address": "https://translate.example/mcp", "uses": ["read", "add"], "days": 90,
            "most": 365})
    );
    assert_eq!(told("", "di@example.test")["uses"], json!(["read"]));
    let open = "translate = true\nadd = false\n";
    let uses = told(open, "cy@example.test")["uses"].clone();
    assert_eq!(uses, json!(["read", "translate"]));
    // Nor is a text added where the store alone is the truth.
    let more = format!("{PEOPLE}[mcp]\nhttp = true\n");
    let mut stored = config(&more);
    stored.truth = reef_config::Truth::Store;
    let host = hosted(Gate::new(&stored, ground.ports()).unwrap());
    let cy = host.sign_in(&ground, "cy@example.test");
    let uses = &host.ask("/auth/me", None, &cy).body["keys"]["uses"];
    assert_eq!(uses, &json!(["read"]));
    ground.clock.advance(Duration::from_mins(20));
    // Where no assistant is served, nobody has one.
    let host = ground.host(PEOPLE);
    let cy = host.sign_in(&ground, "cy@example.test");
    assert_eq!(host.ask("/auth/me", None, &cy).body["keys"], Value::Null);
}

#[test]
fn why_a_key_is_not_made_is_said_of_what_is_wrong_with_it() {
    let (ground, host) = project();
    let di = host.sign_in(&ground, "di@example.test");
    for (wanted, said) in [
        (json!({ "name": " " }), "no name"),
        (json!({ "name": "a", "days": 0 }), "a time no key may"),
        (
            json!({ "name": "a", "uses": ["add"] }),
            "something you may not",
        ),
    ] {
        let refused = host.ask("/api/keys", Some(wanted), &di);
        assert_eq!(refused.refused(), (422, "REEF-AUTH-8"));
        assert!(
            refused.body["detail"].as_str().unwrap().contains(said),
            "{said}"
        );
    }
    let mut made = 0;
    let most = loop {
        let asked = host.ask("/api/keys", Some(json!({ "name": "a" })), &di);
        if asked.status != 201 {
            break asked;
        }
        made += 1;
    };
    assert!(made > 1);
    assert_eq!(most.refused(), (422, "REEF-AUTH-8"));
    let detail = most.body["detail"].as_str().unwrap();
    assert!(detail.contains("as many keys"), "{detail}");
}

#[test]
fn a_key_that_cannot_be_drawn_is_no_fault_of_who_asks() {
    let (ground, host) = project();
    let cy = host.sign_in(&ground, "cy@example.test");
    let ports = Ports {
        random: Arc::new(Undrawn),
        ..ground.ports()
    };
    let host = over(&format!("{PEOPLE}[mcp]\nhttp = true\n"), ports);
    let told = host.ask("/api/keys", Some(json!({ "name": "a" })), &cy);
    assert!(told.status.is_server_error(), "{}", told.status);
    assert_eq!(host.ask("/api/keys", None, &cy).body, json!([]));
}

#[test]
fn the_latest_key_is_listed_first() {
    let (ground, host) = project();
    let cy = host.sign_in(&ground, "cy@example.test");
    for name in ["a", "b", "c"] {
        made(&host, json!({ "name": name }), &cy);
        ground.clock.advance(Duration::from_secs(1));
    }
    let listed = host.ask("/api/keys", None, &cy).body;
    let names: Vec<&Value> = (0..3).map(|at| &listed[at]["name"]).collect();
    assert_eq!(names, ["c", "b", "a"]);
}

#[test]
fn a_project_that_serves_no_assistant_has_no_keys() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let ada = host.sign_in(&ground, "ada@example.test");
    assert_eq!(host.ask("/api/keys", None, &ada).status, 404);
}
