use super::*;

fn place() -> Place {
    Place {
        locale: "nl".to_owned(),
        path: "lang/nl.json".to_owned(),
        key: "a&b".to_owned(),
    }
}

fn answer(status: u16, body: &str) -> Answer {
    Answer {
        status,
        body: body.to_owned(),
    }
}

/// A request as one text: its method and path, and its body.
fn written(request: &Request) -> (String, String) {
    let body = request.body.clone().unwrap_or_default();
    (format!("{request:?}"), body)
}

#[test]
fn each_request_is_the_route_it_is_answered_at() {
    let texts = [Text {
        when: String::new(),
        text: "Hoi".to_owned(),
    }];
    let named = r#""key":"a&b","locale":"nl","path":"lang/nl.json""#;
    let typed = r#""texts":[{"text":"Hoi","when":""}]"#;
    for (request, to, body) in [
        (Request::project(), "GET /api/project", String::new()),
        (
            Request::queue("pt BR"),
            "GET /api/queue?locale=pt%20BR",
            String::new(),
        ),
        (
            Request::message(&place()),
            "GET /api/message?locale=nl&path=lang%2Fnl.json&key=a%26b",
            String::new(),
        ),
        (
            Request::check(&place(), &texts),
            "POST /api/message/check",
            format!("{{{named},{typed}}}"),
        ),
        (
            Request::save(&place(), "v1", &texts),
            "PUT /api/message",
            format!(r#"{{{named},"seen":"v1",{typed}}}"#),
        ),
        (
            Request::moved(&place(), "v1", "approved"),
            "POST /api/message/move",
            format!(r#"{{{named},"seen":"v1","to":"approved"}}"#),
        ),
        (Request::who(), "GET /auth/me", String::new()),
        (Request::ways(), "GET /auth/ways", String::new()),
        (
            Request::mailed("ada@example.test"),
            "POST /auth/link",
            r#"{"email":"ada@example.test"}"#.to_owned(),
        ),
        (Request::out(), "POST /auth/out", "{}".to_owned()),
    ] {
        assert_eq!(written(&request), (to.to_owned(), body));
    }
}

#[test]
fn a_links_token_is_sent_in_a_body_and_shown_nowhere() {
    let token = Secret::new("s3cr3t".to_owned());
    for (link, whom, open) in [
        (Link::Mailed, "/auth/link/check", "/auth/link/open"),
        (Link::Invite, "/auth/invite/check", "/auth/invite/open"),
    ] {
        for (request, path) in [
            (Request::whom(link, &token), whom),
            (Request::open(link, &token), open),
        ] {
            let (to, body) = written(&request);
            assert_eq!(to, format!("POST {path}"));
            assert_eq!(body, r#"{"token":"s3cr3t"}"#);
        }
    }
}

#[test]
fn what_was_asked_for_is_read_or_why_it_did_not_come_is_said() {
    let project = r#"{"source":"en","direction":"ltr","locales":[{"locale":"nl","direction":"ltr","states":["missing"]}]}"#;
    let read: Project = answer(200, project).read().unwrap();
    assert_eq!(read.language("nl").unwrap().states, ["missing"]);
    assert_eq!(read.language("de"), None);

    let said = r#"{"title":"No","detail":"It is not so.","todo":"Ask again."}"#;
    let trouble = answer(500, said).read::<Project>().unwrap_err();
    let expected = Trouble {
        status: Some(500),
        what: "It is not so.".to_owned(),
        todo: "Ask again.".to_owned(),
        signed_out: false,
    };
    assert_eq!(trouble, expected);
    // One that does not say what to do still says what is wrong.
    let trouble = answer(401, r#"{"detail":"Nobody."}"#).done().unwrap_err();
    assert!(!trouble.signed_out);
    assert_eq!(
        (trouble.what.as_str(), trouble.todo.as_str()),
        ("Nobody.", "")
    );
    // A proxy's page, and a body of what was asked for beside a refusal.
    for (status, body) in [(502, "<html>"), (200, "<html>"), (500, project)] {
        let trouble = answer(status, body).read::<Project>().unwrap_err();
        assert!(trouble.what.contains(&status.to_string()), "{trouble:?}");
        assert_ne!(trouble.todo, "");
    }
    assert_eq!(answer(204, "").done(), Ok(()));
    assert_eq!(answer(199, "").done().unwrap_err().status, Some(199));
    assert!(answer(300, "").done().is_err());
    let unanswered = Trouble::unanswered();
    assert_eq!((unanswered.status, unanswered.signed_out), (None, false));
}

#[test]
fn what_came_of_an_edit_is_read_whatever_its_status() {
    let written = r#"{"outcome":"written","state":"reviewed","warnings":[]}"#;
    let written = answer(200, written).edited().unwrap();
    assert!(!written.stale());
    let failed = r#"{"outcome":"failed","problems":[{"check":"syntax","severity":"error","when":"","what":"no"},{"check":"length","severity":"warn","when":"","what":"long"}]}"#;
    let Outcome::Failed { problems } = answer(422, failed).edited().unwrap() else {
        panic!("it failed");
    };
    assert_eq!(
        problems.iter().map(Found::blocks).collect::<Vec<_>>(),
        [true, false]
    );
    for (why, stale) in [("stale", true), ("moved", false)] {
        let refused = format!(r#"{{"outcome":"refused","why":"{why}","what":"a","todo":"b"}}"#);
        assert_eq!(answer(409, &refused).edited().unwrap().stale(), stale);
    }
    // A problem document is none, on the status a stale save is answered with
    // too.
    let trouble = answer(409, r#"{"detail":"It moved."}"#).edited();
    assert_eq!(trouble.unwrap_err().what, "It moved.");
}

#[test]
fn a_session_that_ended_is_told_from_every_other_refusal() {
    let signed_out = |status, said: &str| {
        let body = format!(r#"{{"detail":"No.",{said}}}"#);
        answer(status, &body).done().unwrap_err().signed_out
    };
    for said in [
        r#""code":"REEF-SERVER-1""#,
        r#""code":"REEF-AUTH-1""#,
        r#""kind":"no_session""#,
        r#""kind":"session_idle""#,
        r#""kind":"session_expired""#,
    ] {
        assert!(signed_out(401, said), "{said}");
        assert!(!signed_out(403, said), "{said}");
    }
    // Other credentials that do not hold, and a proxy's own refusal.
    assert!(!signed_out(401, r#""kind":"credentials""#));
    assert!(!answer(401, "<html>").done().unwrap_err().signed_out);
}

#[test]
fn who_uses_the_editor_is_whoever_signed_in_or_whoever_is_here() {
    // `reef edit` has no route of the sign-in.
    assert_eq!(answer(404, "").who().unwrap().id(), "local");
    let ada = r#"{"id":"ada","roles":["admin"],"locales":{"nl":["reviewer"]}}"#;
    assert_eq!(answer(200, ada).who().unwrap().id(), "ada");
    let nobody = r#"{"detail":"Nobody.","code":"REEF-AUTH-1"}"#;
    assert!(answer(401, nobody).who().unwrap_err().signed_out);
    assert!(!answer(503, "").who().unwrap_err().signed_out);
    let eve = r#"{"name":"Eve","roles":[],"locales":{},"until":"2026-12-28T00:00:00Z"}"#;
    let eve: Somebody = answer(200, eve).read().unwrap();
    assert_eq!((eve.id.as_str(), eve.until.is_some()), ("Eve", true));
}

#[test]
fn the_ways_to_sign_in_are_told_apart() {
    let ways: Ways = answer(200, r#"{"ways":["magic-link"]}"#).read().unwrap();
    assert!(ways.mailed() && !ways.invited());
    let ways: Ways = answer(200, r#"{"ways":["invite"]}"#).read().unwrap();
    assert!(!ways.mailed() && ways.invited());
}
