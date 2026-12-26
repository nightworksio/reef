use std::sync::Arc;

use http::{Method, StatusCode};
use lunarlight_moth::TestHost;

use crate::testing::{
    As, DUTCH, ENGLISH, Sent, UNDONE, Unwritable, ask, config, files, host, person, problem, seen,
    server, text,
};
use crate::{Server, local};

const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";

fn unlisted(tag: &str) -> (StatusCode, String) {
    let detail = format!("`{tag}` is not a language the project is translated into.");
    problem(
        404,
        2,
        "No such language",
        &detail,
        UNDONE,
        "Name one of the `locales` of reef.toml.",
    )
}

fn unknown(path: &str, key: &str) -> (StatusCode, String) {
    let detail = format!("The project has no message `{key}` in `{path}`.");
    problem(
        404,
        3,
        "No such message",
        &detail,
        UNDONE,
        "Name a message of a catalog the queue lists.",
    )
}

/// `reef edit`'s API over the files `of`, by `reef.toml` with `more`.
fn edit(of: &[(&str, &str)], more: &str) -> (TestHost<Server>, Arc<lunarlight_testkit::FakeFiles>) {
    let files = files(of);
    let server = server(config(more), &files, &Arc::new(Sent::default()));
    let app = crate::app(server, None).unwrap();
    (host(local(app, crate::testing::PORT)), files)
}

fn project() -> (TestHost<Server>, Arc<lunarlight_testkit::FakeFiles>) {
    edit(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)], "")
}

fn get(host: &TestHost<Server>, uri: &str) -> (StatusCode, String) {
    ask(host, Method::GET, uri, "", &[])
}

/// What `host` answers `body`, an edit of one message naming the version it
/// is at now where it names none itself.
fn send(host: &TestHost<Server>, method: Method, uri: &str, body: &str) -> (StatusCode, String) {
    let edits = ["/api/message", "/api/message/move"].contains(&uri);
    if edits && !body.contains("\"seen\"") {
        return ask(host, method, uri, &seen(host, body), &[]);
    }
    ask(host, method, uri, body, &[])
}

/// The version of the message `key`, its source the same as its key,
/// translated as `text` or not at all, standing in `state`, as the queue
/// lists it.
fn version(key: &str, text: Option<&str>, state: &str) -> String {
    let entry = |text: &str| reef_model::Entry {
        key: reef_model::Key::new(key),
        message: reef_model::Message::new(reef_model::Syntax::Plain, text),
        description: None,
        state: None,
        references: Vec::new(),
    };
    let made = text.map_or_else(
        || "-".to_owned(),
        |text| reef_model::Fingerprint::of(&entry(text)).to_string(),
    );
    format!(
        "{}:{made}:{state}",
        reef_model::Fingerprint::of(&entry(key))
    )
}

/// The fingerprint of the source `text`, as a record holds it.
fn fingerprint(text: &str) -> String {
    let entry = reef_model::Entry {
        key: reef_model::Key::new(text),
        message: reef_model::Message::new(reef_model::Syntax::Plain, text),
        description: None,
        state: None,
        references: Vec::new(),
    };
    reef_model::Fingerprint::of(&entry).to_string()
}

#[test]
fn the_project_is_its_languages_and_their_states() {
    let (host, _) = project();
    assert_eq!(
        get(&host, "/api/project"),
        (
            StatusCode::OK,
            r#"{"source":"en","locales":[{"locale":"nl","states":["missing","outdated","machine","reviewed","approved"]}]}"#
                .to_owned()
        )
    );
}

#[test]
fn the_queue_of_a_language_is_each_message_where_it_stands() {
    let (host, _) = project();
    let hello = version("Hello", Some("Hallo"), "machine");
    let paid = version("Paid on :date", None, "missing");
    let bye = version("Bye", None, "missing");
    assert_eq!(
        get(&host, "/api/queue?locale=nl"),
        (
            StatusCode::OK,
            format!(
                r#"{{"messages":[{{"path":"lang/nl.json","key":"Hello","state":"machine","version":"{hello}"}},{{"path":"lang/nl.json","key":"Paid on :date","state":"missing","version":"{paid}"}},{{"path":"lang/nl.json","key":"Bye","state":"missing","version":"{bye}"}}],"unkept":[],"conflicts":[]}}"#
            )
        )
    );
    let (status, body) = get(&host, "/api/queue?locale=NL&state=machine");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        format!(
            r#"{{"messages":[{{"path":"lang/nl.json","key":"Hello","state":"machine","version":"{hello}"}}],"unkept":[],"conflicts":[]}}"#
        )
    );
}

#[test]
fn a_language_the_project_is_not_translated_into_is_not_found() {
    let (host, _) = project();
    for (uri, tag) in [
        ("/api/queue?locale=de", "de"),
        ("/api/queue?locale=en", "en"),
        ("/api/conflicts?locale=x-", "x-"),
        ("/api/message?locale=de&path=lang/de.json&key=Hello", "de"),
        ("/api/queue", ""),
    ] {
        assert_eq!(get(&host, uri), unlisted(tag), "{uri}");
    }
}

#[test]
fn a_message_is_its_source_its_translation_and_what_the_checks_say() {
    let (host, _) = edit(
        &[
            ("lang/en.json", ENGLISH),
            ("lang/nl.json", "{\n    \"Paid on :date\": \"Betaald\"\n}\n"),
        ],
        "",
    );
    let (status, body) = get(
        &host,
        "/api/message?locale=nl&path=lang/nl.json&key=Paid%20on%20:date",
    );
    assert_eq!(status, StatusCode::OK);
    let key = "Paid on :date";
    assert_eq!(
        body,
        format!(
            r#"{{"path":"lang/nl.json","key":"{key}","source":[{{"when":"","text":"{key}"}}],"translation":[{{"when":"","text":"Betaald"}}],"state":"machine","version":"{}","problems":[{{"check":"placeholders","severity":"error","when":"","what":"`:date` is missing"}}]}}"#,
            version(key, Some("Betaald"), "machine")
        )
    );
    let (status, body) = get(&host, "/api/message?locale=nl&path=lang/nl.json&key=Bye");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        format!(
            r#"{{"path":"lang/nl.json","key":"Bye","source":[{{"when":"","text":"Bye"}}],"translation":null,"state":"missing","version":"{}","problems":[]}}"#,
            version("Bye", None, "missing")
        )
    );
    assert_eq!(
        get(&host, "/api/message?locale=nl&path=lang/nl.json&key=Nope"),
        unknown("lang/nl.json", "Nope")
    );
    assert_eq!(
        get(&host, "/api/message?locale=nl&path=lang/xx.json&key=Bye"),
        unknown("lang/xx.json", "Bye")
    );
}

#[test]
fn a_translation_that_fails_the_checks_is_refused_and_never_written() {
    let (host, files) = project();
    let failing = r#"{"locale":"nl","path":"lang/nl.json","key":"Paid on :date","texts":[{"when":"","text":"Betaald"}]}"#;
    assert_eq!(
        send(&host, Method::PUT, "/api/message", failing),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            r#"{"outcome":"failed","problems":[{"check":"placeholders","severity":"error","when":"","what":"`:date` is missing"}]}"#
                .to_owned()
        )
    );
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    assert_eq!(text(&files, SIDECAR), None);
}

#[test]
fn a_translation_that_passes_is_written_with_its_record() {
    let (host, files) = project();
    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","texts":[{"when":"","text":"Doei"}]}"#;
    assert_eq!(
        send(&host, Method::PUT, "/api/message", saved),
        (
            StatusCode::OK,
            r#"{"outcome":"written","state":"reviewed","warnings":[]}"#.to_owned()
        )
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Doei\"\n}\n"
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        format!(
            "{{\"key\":\"Bye\",\"state\":\"reviewed\",\"fingerprint\":\"{}\",\"by\":\"person:local\",\"text\":\"{}\",\"at\":\"{}\"}}\n",
            fingerprint("Bye"),
            fingerprint("Doei"),
            crate::testing::NOW
        )
    );
}

#[test]
fn an_edit_of_a_message_not_seen_at_a_version_is_stale_and_writes_nothing() {
    let (host, files) = project();
    for (method, uri, body) in [
        (
            Method::PUT,
            "/api/message",
            r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}]}"#,
        ),
        (
            Method::POST,
            "/api/message/move",
            r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"approved"}"#,
        ),
    ] {
        assert_eq!(
            ask(&host, method, uri, body, &[]),
            (
                StatusCode::CONFLICT,
                r#"{"outcome":"refused","why":"stale","what":"it changed since it was read","todo":"read it again, and make the change to what it is now"}"#
                    .to_owned()
            ),
            "{uri}"
        );
    }
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    assert_eq!(text(&files, SIDECAR), None);
}

#[test]
fn an_edit_that_is_refused_says_why_and_what_to_do() {
    let (host, _) = project();
    let stale = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","seen":"-:machine","texts":[{"when":"","text":"Doei"}]}"#;
    assert_eq!(
        send(&host, Method::PUT, "/api/message", stale),
        (
            StatusCode::CONFLICT,
            r#"{"outcome":"refused","why":"stale","what":"it changed since it was read","todo":"read it again, and make the change to what it is now"}"#
                .to_owned()
        )
    );
    let untranslated = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","to":"reviewed"}"#;
    assert_eq!(
        send(&host, Method::POST, "/api/message/move", untranslated),
        (
            StatusCode::CONFLICT,
            r#"{"outcome":"refused","why":"untranslated","what":"it has no translation to move","todo":"write one, and move that"}"#
                .to_owned()
        )
    );
    // A language the project has none of is no edit, as on every route.
    let unknown = r#"{"locale":"de","path":"lang/de.json","key":"Bye","to":"reviewed"}"#;
    assert_eq!(
        send(&host, Method::POST, "/api/message/move", unknown),
        unlisted("de")
    );
    let nowhere = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"missing"}"#;
    let (status, body) = send(&host, Method::POST, "/api/message/move", nowhere);
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        body,
        r#"{"outcome":"refused","why":"moved","what":"no transition leads from `machine` to `missing`","todo":"add a `[[workflow.transition]]`, or move it where one leads"}"#
    );
    let unlisted = r#"{"locale":"","path":"lang/nl.json","key":"Hello","to":"missing"}"#;
    assert_eq!(
        send(&host, Method::POST, "/api/message/move", unlisted),
        self::unlisted("")
    );
}

#[test]
fn a_record_in_conflict_or_unread_holds_its_messages_back() {
    let conflicted = format!(
        "{}\n{}\n",
        r#"{"key":"Hello","state":"machine"}"#, r#"{"key":"Hello","state":"reviewed"}"#
    );
    let (host, _) = edit(
        &[
            ("lang/en.json", ENGLISH),
            ("lang/nl.json", DUTCH),
            (SIDECAR, &conflicted),
        ],
        "",
    );
    let (status, body) = get(&host, "/api/queue?locale=nl&state=conflict");
    assert_eq!(status, StatusCode::OK);
    let conflict = r#"{"path":"lang/nl.json","what":"`Hello` was moved on two branches, to `machine` and `reviewed`; choose where it stands"}"#;
    assert_eq!(
        body,
        format!(
            r#"{{"messages":[{{"path":"lang/nl.json","key":"Hello","state":"conflict","version":"{}"}}],"unkept":[],"conflicts":[{conflict}]}}"#,
            version("Hello", Some("Hallo"), "missing")
        )
    );
    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}]}"#;
    let (status, body) = send(&host, Method::PUT, "/api/message", saved);
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        body.starts_with(r#"{"outcome":"refused","why":"unkept","#),
        "{body}"
    );

    let (host, _) = edit(
        &[
            ("lang/en.json", ENGLISH),
            ("lang/nl.json", DUTCH),
            (SIDECAR, "not json\n"),
        ],
        "",
    );
    let (status, body) = get(&host, "/api/queue?locale=nl");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        r#"{"messages":[],"unkept":[{"path":".reef/state/nl/lang/nl.json.jsonl","what":"line 1: this is not a record: expected ident; write the record as Reef does, or remove the line and run Reef again"}],"conflicts":[]}"#
    );
}

#[test]
fn many_messages_are_approved_each_as_it_was_seen_or_outdated() {
    let (host, files) = edit(
        &[
            ("lang/en.json", ENGLISH),
            (
                "lang/nl.json",
                "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Doei\"\n}\n",
            ),
        ],
        "",
    );
    for key in ["Hello", "Bye"] {
        let moved =
            format!(r#"{{"locale":"nl","path":"lang/nl.json","key":"{key}","to":"reviewed"}}"#);
        let (status, _) = send(&host, Method::POST, "/api/message/move", &moved);
        assert_eq!(status, StatusCode::OK);
    }
    let (hello, bye) = (
        version("Hello", Some("Hallo"), "reviewed"),
        version("Bye", Some("Doei"), "reviewed"),
    );
    let (_, listed) = get(&host, "/api/queue?locale=nl&state=reviewed");
    assert!(listed.contains(&hello) && listed.contains(&bye), "{listed}");
    // Bye is written anew after the reviewer listed it.
    let saved = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","texts":[{"when":"","text":"Dag"}],"to":"reviewed"}"#;
    let (status, _) = send(&host, Method::PUT, "/api/message", saved);
    assert_eq!(status, StatusCode::OK);
    let approve = format!(
        r#"{{"locale":"nl","action":"approve","messages":[{{"path":"lang/nl.json","key":"Bye","seen":"{bye}"}},{{"path":"lang/nl.json","key":"Paid on :date"}},{{"path":"lang/nl.json","key":"Hello","seen":"{hello}"}}]}}"#
    );
    let stale = r#""outcome":"refused","why":"stale","what":"it changed since it was read","todo":"read it again, and make the change to what it is now""#;
    assert_eq!(
        send(&host, Method::POST, "/api/bulk", &approve),
        (
            StatusCode::OK,
            format!(
                r#"{{"outcomes":[{{"path":"lang/nl.json","key":"Bye",{stale}}},{{"path":"lang/nl.json","key":"Paid on :date",{stale}}},{{"path":"lang/nl.json","key":"Hello","outcome":"written","state":"approved","warnings":[]}}]}}"#
            )
        )
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Dag\"\n}\n"
    );
    // Marking one outdated moves nothing forward, and names no version.
    let outdated =
        r#"{"locale":"nl","action":"outdated","messages":[{"path":"lang/nl.json","key":"Hello"}]}"#;
    assert_eq!(
        send(&host, Method::POST, "/api/bulk", outdated),
        (
            StatusCode::OK,
            r#"{"outcomes":[{"path":"lang/nl.json","key":"Hello","outcome":"written","state":"outdated","warnings":[]}]}"#
                .to_owned()
        )
    );
    assert!(
        text(&files, SIDECAR)
            .unwrap()
            .contains(r#""state":"outdated""#)
    );
    let german = r#"{"locale":"de","action":"approve","messages":[]}"#;
    assert_eq!(
        send(&host, Method::POST, "/api/bulk", german),
        unlisted("de")
    );
}

#[test]
fn a_move_is_held_to_the_roles_of_who_asks() {
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    let app = crate::app(server, None).unwrap();
    let app = app.admitting(As(person("ana", &["translator"])));
    let host = crate::testing::host(app);
    let moved = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"reviewed"}"#;
    assert_eq!(
        send(&host, Method::POST, "/api/message/move", moved),
        (
            StatusCode::FORBIDDEN,
            r#"{"outcome":"refused","why":"moved","what":"the move needs the role `reviewer`","todo":"ask someone who holds it in this locale"}"#
                .to_owned()
        )
    );
}

#[test]
fn nothing_is_answered_to_a_request_nobody_was_admitted_to() {
    let files = files(&[("lang/en.json", ENGLISH)]);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    let host = crate::testing::host(crate::app(server, None).unwrap());
    let nobody = problem(
        401,
        1,
        "Who asks is not known",
        "The request does not say who sent it.",
        UNDONE,
        "Sign in, or open the editor `reef edit` serves on this machine.",
    );
    let message = "locale=nl&path=lang/nl.json&key=Hello";
    for uri in [
        "/api/project".to_owned(),
        "/api/queue?locale=nl".to_owned(),
        "/api/conflicts?locale=nl".to_owned(),
        format!("/api/message?{message}"),
        format!("/api/message/context?{message}"),
        format!("/api/message/comments?{message}"),
        format!("/api/message/history?{message}"),
    ] {
        assert_eq!(get(&host, &uri), nobody, "{uri}");
    }
    for (method, uri, body) in crate::testing::CHANGING {
        let method: Method = method.parse().unwrap();
        assert_eq!(ask(&host, method, uri, body, &[]), nobody, "{uri}");
    }
}

#[test]
fn a_project_that_does_not_read_or_files_that_do_not_write_are_problems() {
    let (host, _) = edit(
        &[
            ("lang/en.json", ENGLISH),
            (".reef/glossary.toml", "[[term]\n"),
        ],
        "",
    );
    let unread = problem(
        500,
        4,
        "The project could not be read",
        "The project could not be read: .reef/glossary.toml: .reef/glossary.toml:1:8: unclosed \
         array table, expected `]`; write it as the glossary's example does.",
        UNDONE,
        "Put the file right, and ask again.",
    );
    assert_eq!(get(&host, "/api/queue?locale=nl"), unread);
    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","texts":[{"when":"","text":"Doei"}]}"#;
    assert_eq!(send(&host, Method::PUT, "/api/message", saved), unread);

    let fake = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let mut server = server(config(""), &fake, &Arc::new(Sent::default()));
    server.files = Arc::new(Unwritable(Arc::clone(&fake), ""));
    let host = crate::testing::host(local(
        crate::app(server, None).unwrap(),
        crate::testing::PORT,
    ));
    assert_eq!(
        send(&host, Method::PUT, "/api/message", saved),
        problem(
            500,
            5,
            "A file could not be written",
            "`.reef/memory/en-nl.jsonl` could not be written.",
            "Nothing was saved: every file is as it was.",
            "Make the files writable, and save again.",
        )
    );
    assert_eq!(text(&fake, "lang/nl.json").unwrap(), DUTCH);
    let below = lunarlight_files::Below::new("lang/nl.json").unwrap();
    let unwritable = Unwritable(fake, "");
    let removed = lunarlight_files::Files::remove(&unwritable, &below);
    assert_eq!(lunarlight_testkit::answered(removed).unwrap(), Ok(true));
}

#[test]
fn a_warning_is_said_and_a_listing_its_file_cannot_take_is_refused() {
    let (host, _) = edit(
        &[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)],
        "[checks]\nplaceholders = \"warn\"\n",
    );
    let saved = r#"{"locale":"nl","path":"lang/nl.json","key":"Paid on :date","texts":[{"when":"","text":"Betaald"}]}"#;
    assert_eq!(
        send(&host, Method::PUT, "/api/message", saved),
        (
            StatusCode::OK,
            r#"{"outcome":"written","state":"reviewed","warnings":[{"check":"placeholders","severity":"warn","when":"","what":"`:date` is missing"}]}"#
                .to_owned()
        )
    );
    let files = files(&[("fastlane/metadata/en-US/name.txt", "App\n")]);
    let text = "[project]\nsource = \"en-US\"\nlocales = [\"de-DE\"]\n\
                [[catalog]]\nformat = \"fastlane\"\npath = \"fastlane/metadata/{locale}/*.txt\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let server = server(config, &files, &Arc::new(Sent::default()));
    // What the server shows of itself names no file and no secret.
    let shown = format!("{server:?}");
    assert!(
        shown.starts_with("Server { pushes: Queue { name: QueueName(\"pushes\")"),
        "{shown}"
    );
    assert!(shown.ends_with("}, .. }"), "{shown}");
    let host = crate::testing::host(local(
        crate::app(server, None).unwrap(),
        crate::testing::PORT,
    ));
    let named = r#"{"locale":"de-DE","path":"fastlane/metadata/de-DE/name.txt","key":"name","texts":[{"when":"","text":"Name\n"}]}"#;
    let (status, body) = send(&host, Method::PUT, "/api/message", named);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body.starts_with(
            r#"{"outcome":"refused","why":"unwritable","what":"its file cannot take it"#
        ),
        "{body}"
    );
}

/// `reef edit`'s API over `files` as `wrapped` reads and writes them.
fn over(
    fake: &Arc<lunarlight_testkit::FakeFiles>,
    wrapped: Arc<dyn lunarlight_files::DynFiles + Send>,
) -> TestHost<Server> {
    let mut server = server(config(""), fake, &Arc::new(Sent::default()));
    server.files = wrapped;
    crate::testing::host(local(
        crate::app(server, None).unwrap(),
        crate::testing::PORT,
    ))
}

#[test]
fn a_record_that_cannot_be_written_leaves_every_file_as_it_was() {
    let fake = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let host = over(&fake, Arc::new(Unwritable(Arc::clone(&fake), SIDECAR)));
    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","texts":[{"when":"","text":"Doei"}]}"#;
    assert_eq!(
        send(&host, Method::PUT, "/api/message", saved),
        problem(
            500,
            5,
            "A file could not be written",
            "`.reef/state/nl/lang/nl.json.jsonl` could not be written.",
            "Nothing was saved: every file is as it was.",
            "Make the files writable, and save again.",
        )
    );
    assert_eq!(text(&fake, "lang/nl.json").unwrap(), DUTCH);
    assert_eq!(text(&fake, SIDECAR), None);
    assert_eq!(text(&fake, ".reef/memory/en-nl.jsonl"), None);
}

#[test]
fn a_save_of_a_file_that_changed_while_it_was_made_is_stale_and_writes_nothing() {
    let fake = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let host = over(
        &fake,
        Arc::new(crate::testing::Meddled(Arc::clone(&fake), "lang/nl.json")),
    );
    let saved =
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","texts":[{"when":"","text":"Doei"}]}"#;
    // Read before anyone changes it.
    let saved = &seen(&over(&fake, Arc::clone(&fake) as _), saved);
    assert_eq!(
        send(&host, Method::PUT, "/api/message", saved),
        (
            StatusCode::CONFLICT,
            r#"{"outcome":"refused","why":"stale","what":"it changed since it was read","todo":"read it again, and make the change to what it is now"}"#
                .to_owned()
        )
    );
    assert_eq!(
        text(&fake, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hoi\"\n}\n"
    );
    assert_eq!(text(&fake, SIDECAR), None);
    assert_eq!(text(&fake, ".reef/memory/en-nl.jsonl"), None);
    // An edit that was not to be written says what it was.
    let missing = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","to":"reviewed"}"#;
    let (status, _) = send(&host, Method::POST, "/api/message/move", missing);
    assert_eq!(status, StatusCode::CONFLICT);
    // Once nobody changes it in between, it is saved.
    let (status, _) = send(&host, Method::PUT, "/api/message", saved);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        text(&fake, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hoi\",\n    \"Bye\": \"Doei\"\n}\n"
    );
    let meddled = crate::testing::Meddled(Arc::clone(&fake), "lang/nl.json");
    let below = lunarlight_files::Below::new(SIDECAR).unwrap();
    let removed = lunarlight_files::Files::remove(&meddled, &below);
    assert_eq!(lunarlight_testkit::answered(removed).unwrap(), Ok(true));
    // A record changed underneath stales the move to be written in it; an
    // edit not to be written says its own.
    let fake = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let host = over(
        &fake,
        Arc::new(crate::testing::Meddled(Arc::clone(&fake), SIDECAR)),
    );
    let both = r#"{"locale":"nl","action":"outdated","messages":[{"path":"lang/nl.json","key":"Hello"},{"path":"lang/nl.json","key":"Nope"}]}"#;
    assert_eq!(
        send(&host, Method::POST, "/api/bulk", both),
        (
            StatusCode::OK,
            r#"{"outcomes":[{"path":"lang/nl.json","key":"Hello","outcome":"refused","why":"stale","what":"it changed since it was read","todo":"read it again, and make the change to what it is now"},{"path":"lang/nl.json","key":"Nope","outcome":"refused","why":"unknown","what":"`lang/en.json` has no message `Nope` in the source language","todo":"name one it has"}]}"#
                .to_owned()
        )
    );
}

#[test]
fn an_approval_of_a_message_whose_source_changed_since_it_was_listed_is_stale() {
    // Hello is translated, and has no record: only its source changes.
    let (host, files) = project();
    // Without a record, it stands where an untracked translation lands,
    // made anew from the files each time: never behind its source.
    let listed = version("Hello", Some("Hallo"), "machine");
    let (_, queue) = get(&host, "/api/queue?locale=nl&state=machine");
    assert!(queue.contains(&listed), "{queue}");
    let source = ENGLISH.replace(r#""Hello": "Hello""#, r#""Hello": "Hello there""#);
    let below = lunarlight_files::Below::new("lang/en.json").unwrap();
    let written = lunarlight_files::Files::write(
        &*files,
        &below,
        source.into_bytes(),
        lunarlight_files::Kept::SHARED,
    );
    lunarlight_testkit::answered(written).unwrap().unwrap();
    let approve = format!(
        r#"{{"locale":"nl","action":"approve","messages":[{{"path":"lang/nl.json","key":"Hello","seen":"{listed}"}}]}}"#
    );
    assert_eq!(
        send(&host, Method::POST, "/api/bulk", &approve),
        (
            StatusCode::OK,
            r#"{"outcomes":[{"path":"lang/nl.json","key":"Hello","outcome":"refused","why":"stale","what":"it changed since it was read","todo":"read it again, and make the change to what it is now"}]}"#
                .to_owned()
        )
    );
    assert_eq!(text(&files, SIDECAR), None);
    // Listed again, it names the new source.
    let (_, queue) = get(&host, "/api/queue?locale=nl&state=machine");
    assert!(!queue.contains(&listed), "{queue}");
    assert!(
        queue.contains(&listed[listed.find(':').unwrap()..]),
        "{queue}"
    );
}

/// The editor's API over `files` under `config`, as `who` asks.
fn as_one(
    files: &Arc<lunarlight_testkit::FakeFiles>,
    more: &str,
    who: reef_workflow::Person,
) -> TestHost<Server> {
    let server = server(config(more), files, &Arc::new(Sent::default()));
    crate::testing::host(crate::app(server, None).unwrap().admitting(As(who)))
}

#[test]
fn a_text_changed_in_git_takes_a_step_that_needs_someone_else_as_the_workflow_says() {
    // Ana wrote `Hallo`; someone changed it to `Hoi` in git.
    let record = format!(
        "{{\"key\":\"Hello\",\"state\":\"reviewed\",\"fingerprint\":\"{}\",\"by\":\"person:ana\",\"text\":\"{}\",\"at\":\"2026-12-01T00:00:00Z\"}}\n",
        fingerprint("Hello"),
        fingerprint("Hallo")
    );
    let checkout = || {
        files(&[
            ("lang/en.json", ENGLISH),
            ("lang/nl.json", "{\n    \"Hello\": \"Hoi\"\n}\n"),
            (SIDECAR, &record),
        ])
    };
    let twice = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"reviewed-twice"}"#;
    let bo = || person("bo", &["reviewer"]);
    // A strict workflow takes whoever wrote it to be anyone, Bo too.
    let strict = "[workflow]\npreset = \"strict\"\n";
    let fake = checkout();
    assert_eq!(
        send(&as_one(&fake, strict, bo()), Method::POST, "/api/message/move", twice),
        (
            StatusCode::FORBIDDEN,
            r#"{"outcome":"refused","why":"moved","what":"the move needs someone other than who wrote the text, and who wrote it is not known","todo":"have the text saved in Reef, then ask someone else"}"#
                .to_owned()
        )
    );
    // Once Ana saves it in Reef, Bo takes the step.
    let saved = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}],"to":"reviewed"}"#;
    let ana = as_one(&fake, strict, person("ana", &["translator"]));
    let (status, _) = send(&ana, Method::PUT, "/api/message", saved);
    assert_eq!(status, StatusCode::OK);
    let (status, body) = send(
        &as_one(&fake, strict, bo()),
        Method::POST,
        "/api/message/move",
        twice,
    );
    assert_eq!(
        (status, body.contains(r#""state":"reviewed-twice""#)),
        (StatusCode::OK, true),
        "{body}"
    );
    // A workflow that takes such an author to be nobody lets Bo take it.
    let trusting = "[workflow]\npreset = \"strict\"\nunknown_author = \"nobody\"\n";
    let fake = checkout();
    let (status, body) = send(
        &as_one(&fake, trusting, bo()),
        Method::POST,
        "/api/message/move",
        twice,
    );
    assert_eq!(
        (status, body.contains(r#""state":"reviewed-twice""#)),
        (StatusCode::OK, true),
        "{body}"
    );
}

#[test]
fn a_move_records_no_text_nobody_saved_and_a_save_does() {
    // Ana's record, as an older Reef wrote it, keeps no text.
    let record = format!(
        "{{\"key\":\"Hello\",\"state\":\"reviewed\",\"fingerprint\":\"{}\",\"by\":\"person:ana\",\"at\":\"2026-12-01T00:00:00Z\"}}\n",
        fingerprint("Hello")
    );
    let fake = files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (SIDECAR, &record),
    ]);
    let bo = as_one(&fake, "", person("bo", &["reviewer"]));
    let approve = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"approved"}"#;
    let (status, _) = send(&bo, Method::POST, "/api/message/move", approve);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        text(&fake, SIDECAR).unwrap(),
        format!(
            "{{\"key\":\"Hello\",\"state\":\"approved\",\"fingerprint\":\"{}\",\"by\":\"person:bo\",\"author\":\"person:ana\",\"at\":\"{}\"}}\n",
            fingerprint("Hello"),
            crate::testing::NOW
        )
    );
    // Under a strict workflow such a text waits for someone to save it.
    let strict = "[workflow]\npreset = \"strict\"\n";
    let fake = files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (SIDECAR, &record),
    ]);
    let twice = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"reviewed-twice"}"#;
    let (status, body) = send(
        &as_one(&fake, strict, person("bo", &["reviewer"])),
        Method::POST,
        "/api/message/move",
        twice,
    );
    assert_eq!(
        (status, body.contains(r#""why":"moved""#)),
        (StatusCode::FORBIDDEN, true),
        "{body}"
    );
    let saved = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hallo"}],"to":"reviewed"}"#;
    let (status, _) = send(
        &as_one(&fake, strict, person("ana", &["translator"])),
        Method::PUT,
        "/api/message",
        saved,
    );
    assert_eq!(status, StatusCode::OK);
    assert!(
        text(&fake, SIDECAR)
            .unwrap()
            .contains(&format!("\"text\":\"{}\"", fingerprint("Hallo")))
    );
}

#[test]
fn a_project_whose_truth_is_not_its_files_is_not_served_as_if_it_were() {
    for (truth, why) in [
        (
            "store",
            "`store` truth is not served by the API yet: an edit there writes a sheet and its record, two records of the store",
        ),
        (
            "hybrid",
            "`hybrid` truth waits for lunarlight-merge, the three-way merge its sync is made of",
        ),
    ] {
        let toml = format!(
            "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"{truth}\"\n\n\
             [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n"
        );
        let config = reef_config::read("reef.toml", &toml).unwrap();
        let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
        let server = server(config, &files, &Arc::new(Sent::default()));
        let host = crate::testing::host(
            crate::app(server, None)
                .unwrap()
                .admitting(As(person("ana", &["admin"]))),
        );
        let untruthful = problem(
            501,
            19,
            "Not served in this truth",
            &format!("{why}."),
            UNDONE,
            "Serve the project with `truth = \\\"files\\\"` until the API serves its truth.",
        );
        assert_eq!(get(&host, "/api/queue?locale=nl"), untruthful, "{truth}");
        let saved = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","texts":[{"when":"","text":"Hoi"}]}"#;
        assert_eq!(
            send(&host, Method::PUT, "/api/message", saved),
            untruthful,
            "{truth}"
        );
        let suggest = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello"}"#;
        assert_eq!(
            send(&host, Method::POST, "/api/message/suggest", suggest),
            untruthful,
            "{truth}"
        );
        assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    }
}

#[test]
fn a_queue_is_of_its_language_alone_and_of_what_there_is_to_translate() {
    let toml = "[project]\nsource = \"en\"\nlocales = [\"de\", \"nl\"]\n\n\
                [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n";
    let config = reef_config::read("reef.toml", toml).unwrap();
    let files = files(&[(
        "lang/en.json",
        "{\n    \"Hello\": \"Hello\",\n    \"Blank\": \"\"\n}\n",
    )]);
    let server = server(config, &files, &Arc::new(Sent::default()));
    let host = crate::testing::host(local(
        crate::app(server, None).unwrap(),
        crate::testing::PORT,
    ));
    assert_eq!(
        get(&host, "/api/queue?locale=nl"),
        (
            StatusCode::OK,
            format!(
                r#"{{"messages":[{{"path":"lang/nl.json","key":"Hello","state":"missing","version":"{}"}}],"unkept":[],"conflicts":[]}}"#,
                version("Hello", None, "missing")
            )
        )
    );
}
