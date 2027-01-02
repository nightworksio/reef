use super::*;

fn place() -> Place {
    Place {
        locale: "nl".to_owned(),
        path: "lang/nl.json".to_owned(),
        key: "a&b".to_owned(),
    }
}

fn seen() -> Seen {
    Seen {
        path: "lang/nl.json".to_owned(),
        key: "a&b".to_owned(),
        seen: "v1".to_owned(),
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
    let one = r#"{"key":"a&b","path":"lang/nl.json","seen":"v1"}"#;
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
        (
            Request::context(&place()),
            "GET /api/message/context?locale=nl&path=lang%2Fnl.json&key=a%26b",
            String::new(),
        ),
        (
            Request::comments(&place()),
            "GET /api/message/comments?locale=nl&path=lang%2Fnl.json&key=a%26b",
            String::new(),
        ),
        (
            Request::history(&place()),
            "GET /api/message/history?locale=nl&path=lang%2Fnl.json&key=a%26b",
            String::new(),
        ),
        (
            Request::comment(&place(), "Hm"),
            "POST /api/message/comments",
            format!(r#"{{{named},"text":"Hm"}}"#),
        ),
        (
            Request::suggest(&place()),
            "POST /api/message/suggest",
            format!("{{{named}}}"),
        ),
        (
            Request::conflicts("pt BR"),
            "GET /api/conflicts?locale=pt%20BR",
            String::new(),
        ),
        (
            Request::settle(&place(), "c1"),
            "POST /api/conflicts/settle",
            format!(r#"{{"choice":"c1",{named}}}"#),
        ),
        (
            Request::bulk("nl", Act::Approve, &[seen()]),
            "POST /api/bulk",
            format!(r#"{{"action":"approve","locale":"nl","messages":[{one}]}}"#),
        ),
        (
            Request::bulk("nl", Act::Outdated, &[]),
            "POST /api/bulk",
            r#"{"action":"outdated","locale":"nl","messages":[]}"#.to_owned(),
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
fn messages_translated_again_are_named_by_where_they_are() {
    let spot = Spot {
        path: "lang/nl.json".to_owned(),
        key: "a&b".to_owned(),
    };
    let body = r#"{"locale":"nl","messages":[{"key":"a&b","path":"lang/nl.json"}]}"#;
    assert_eq!(
        written(&Request::again("nl", &[spot])),
        ("POST /api/translate".to_owned(), body.to_owned())
    );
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
    let project = r#"{"source":"en","direction":"ltr","locales":[{"locale":"nl","direction":"ltr","states":["missing"],"may":{"translate":true,"review":false,"approve":false}}]}"#;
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
        storeless: false,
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
        r#""code":"REEF-AUTH-7""#,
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
    assert_eq!(eve.name.as_deref(), Some("Eve"));
    assert!(eve.until.is_some() && eve.invites.is_none());
    // Whom an invite let in has an id and a name, and an admin what they give.
    let eve = r#"{"id":"invite-1","name":"Eve","roles":[],"locales":{},"invites":{"roles":[],"locales":{"nl":["admin"]},"days":30,"most":365}}"#;
    let Who::Signed(eve) = answer(200, eve).who().unwrap() else {
        panic!("she signed in");
    };
    assert_eq!(
        (eve.id.as_str(), eve.name.as_deref()),
        ("invite-1", Some("Eve"))
    );
    assert_eq!(eve.invites.unwrap().most, 365);
}

#[test]
fn the_ways_to_sign_in_are_told_apart() {
    let ways: Ways = answer(200, r#"{"ways":["magic-link"]}"#).read().unwrap();
    assert!(ways.mailed() && !ways.invited());
    let ways: Ways = answer(200, r#"{"ways":["invite"]}"#).read().unwrap();
    assert!(!ways.mailed() && ways.invited());
    assert_eq!(ways.provided().count(), 0);
    assert!(!ways.passkeys());
    let ways: Ways = answer(200, r#"{"ways":["invite","passkey"]}"#)
        .read()
        .unwrap();
    assert!(ways.passkeys());
    let ways = r#"{"ways":["oidc","magic-link","github"],"providers":{"github":"GitHub","oidc":"Example"}}"#;
    let ways: Ways = answer(200, ways).read().unwrap();
    let provided: Vec<(&str, String)> = ways.provided().collect();
    assert_eq!(
        provided,
        [
            ("Example", "/auth/with/oidc".to_owned()),
            ("GitHub", "/auth/with/github".to_owned()),
        ]
    );
}

#[test]
fn a_server_without_a_store_is_told_from_one_that_failed() {
    let storeless = |status, code: &str| {
        let body = format!(r#"{{"detail":"No.","code":"{code}"}}"#);
        answer(status, &body).done().unwrap_err().storeless
    };
    assert!(storeless(501, "REEF-SERVER-12"));
    assert!(!storeless(503, "REEF-SERVER-14"));
    assert!(!Trouble::said("a".to_owned(), "b".to_owned()).storeless);
}

#[test]
fn what_is_beside_a_message_is_read_with_what_it_leaves_out() {
    let context = r#"{"glossary":[{"source":"Bye","use":"Doei"},{"source":"Reef","keep":true,"forbid":["Rif"],"note":"Us","locale_note":"Zo"}],"memory":[{"score":90,"source":[{"text":"Bye"}],"translation":[{"when":"one","text":"Dag"}]}],"usages":[{"file":"a.php","line":3,"call":"__","snippet":{"from":1,"code":"x"}},{"file":"b.php","line":4,"call":"__","component":"Cart"}]}"#;
    let context: Context = answer(200, context).read().unwrap();
    let [bye, reef] = &context.glossary[..] else {
        panic!("{context:?}");
    };
    assert_eq!(bye.required.as_deref(), Some("Doei"));
    assert!(!bye.keep && reef.keep);
    assert_eq!(reef.forbidden, ["Rif"]);
    let notes = (reef.note.as_deref(), reef.locale_note.as_deref());
    assert_eq!(notes, (Some("Us"), Some("Zo")));
    let remembered = &context.memory[0];
    assert_eq!(
        (remembered.score, remembered.source[0].when.as_str()),
        (90, "")
    );
    assert_eq!(remembered.translation[0].when, "one");
    let usages: Vec<_> = context
        .usages
        .iter()
        .map(|usage| {
            (
                usage.line,
                usage.component.is_some(),
                usage.snippet.is_some(),
            )
        })
        .collect();
    assert_eq!(usages, [(3, false, true), (4, true, false)]);
    assert_eq!(context.picture, None);
    let shown = r#"{"glossary":[],"memory":[],"usages":[],"picture":{"digest":"a&b","page":"/login","whole":true}}"#;
    let picture = answer(200, shown).read::<Context>().unwrap().picture;
    let picture = picture.unwrap();
    assert_eq!(picture.address(), "/api/picture?digest=a%26b");
    assert_eq!((picture.page.as_str(), picture.whole), ("/login", true));
}

#[test]
fn what_an_engine_what_people_and_what_many_came_to_is_read() {
    let suggested = |body: &str| answer(200, body).read::<Suggestion>().unwrap();
    assert_eq!(suggested(r#"{"outcome":"unasked"}"#), Suggestion::Unasked);
    let proposed = suggested(
        r#"{"outcome":"proposed","engine":"deepl","texts":[{"when":"","text":"Doei"}],"warnings":[]}"#,
    );
    assert_eq!(proposed.texts().unwrap()[0].text, "Doei");
    let failed = suggested(
        r#"{"outcome":"failed","texts":null,"problems":[],"silent":[{"engine":"deepl","why":"it did not answer"}]}"#,
    );
    let Suggestion::Failed { silent, .. } = &failed else {
        panic!("{failed:?}");
    };
    assert_eq!(silent[0].why, "it did not answer");

    let comments: Vec<Comment> = answer(200, r#"[{"by":"ada","at":"t","text":"Hm","name":"Ada"}]"#)
        .read()
        .unwrap();
    let said = (comments[0].text.as_str(), comments[0].name.as_deref());
    assert_eq!(said, ("Hm", Some("Ada")));
    let history: Vec<Event> = answer(
        200,
        r#"[{"by":"person:ada","at":"t","state":"machine","wrote":true}]"#,
    )
    .read()
    .unwrap();
    assert!(history[0].wrote);
    let conflicts: Vec<Conflict> = answer(200, r#"[{"path":"a","key":"b","what":"c","choices":[{"id":"1","state":"machine","by":null,"at":null,"file":true,"current":true}]}]"#)
        .read()
        .unwrap();
    assert!(conflicts[0].choices[0].file);
    // A message the files and the store each changed has sides, and no choice.
    let sided = r#"[{"path":"a","key":"b","what":"c","choices":[],"sides":[{"side":"file","id":"1","texts":null,"state":null,"by":null,"at":null}]}]"#;
    let conflicts: Vec<Conflict> = answer(200, sided).read().unwrap();
    for (body, waits) in [
        (r#"{"state":"machine"}"#, false),
        (r#"{"state":"missing","waits":true}"#, true),
    ] {
        assert_eq!(answer(200, body).read::<Settled>().unwrap().waits, waits);
    }
    let side = &conflicts[0].sides[0];
    assert_eq!((side.side, side.id.as_deref()), (Which::File, Some("1")));
    assert_eq!((&side.texts, &side.name), (&None, &None));
    let done = r#"{"outcomes":[{"path":"a","key":"b","outcome":"written","state":"approved","warnings":[]},{"path":"a","key":"c","outcome":"refused","why":"stale","what":"x","todo":"y"}]}"#;
    let done: Done = answer(200, done).read().unwrap();
    assert!(!done.outcomes[0].outcome.stale() && done.outcomes[1].outcome.stale());
}

#[test]
fn an_answer_that_is_logged_says_its_status_and_not_the_link_in_it() {
    let made = answer(201, r#"{"link":"https://reef.example/invite#a-link"}"#);
    assert_eq!(format!("{made:?}"), "answered 201");
}
