use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use http::{Method, StatusCode};
use lunarlight_moth::{App, TestHost};
use lunarlight_moth_queue::{AppQueues, Delivery, MessageId, QueueName, Verdict};
use lunarlight_testkit::{FakeFiles, answered};
use reef_context::Scanned;
use reef_engines::{Ask, Engine, EngineError, Kind, Proposal, Proposed, Said};
use reef_model::{Key, Usage};
use reef_workflow::Person;

use crate::Server;
use crate::testing::{
    As, DUTCH, ENGLISH, Meddled, Sent, UNDONE, Unwritable, ask, config, files, files as files_of,
    host, person, problem, server, text,
};

/// An engine that answers each ask with the next of its answers, and with
/// an error once there are none, each call costing what it says.
struct Scripted {
    answers: Mutex<VecDeque<&'static str>>,
    /// How many asks it had.
    asked: Arc<AtomicUsize>,
    /// What each call costs.
    costs: u64,
}

impl Engine for Scripted {
    fn id(&self) -> &'static str {
        "scripted"
    }

    fn kind(&self) -> Kind {
        Kind::Llm
    }

    fn version(&self) -> String {
        "1".to_owned()
    }

    fn propose(&self, asks: &[Ask<'_>]) -> impl Future<Output = Proposed> + Send {
        self.asked.fetch_add(asks.len(), Ordering::SeqCst);
        let mut answers = self.answers.lock().unwrap();
        let mut answer = || match answers.pop_front() {
            Some(text) => Ok(Proposal {
                engine: "scripted".to_owned(),
                texts: vec![Said::new("", text)],
                confidence: None,
                note: None,
            }),
            None => Err(EngineError::Refused("no more".to_owned())),
        };
        let answers = asks.iter().map(|_| answer()).collect();
        std::future::ready(Proposed {
            answers,
            spent: self.costs,
        })
    }
}

const SCRIPTED: &str = "[[engine]]\nid = \"scripted\"\nkind = \"llm\"\nprovider = \"anthropic\"\nmodel = \"claude-sonnet-5-5\"\nsecret = \"ANTHROPIC_KEY\"\n[route]\ndefault = \"scripted\"\n";

const CONTEXT: &str = r#"{"glossary":[{"source":"Bye","use":"Doei"}],"memory":[{"score":100,"source":[{"text":"Bye"}],"translation":[{"text":"Dag"}]}],"usages":[{"file":"app/Bye.php","line":3,"call":"__","snippet":{"from":1,"code":"<?php\n\n__('Bye');"}}]}"#;

/// What a suggestion that lost its placeholder comes to.
const FAILED: &str = r#"{"outcome":"failed","texts":[{"when":"","text":"Betaald"}],"problems":[{"check":"placeholders","severity":"error","when":"","what":"`:date` is missing"}],"silent":[]}"#;

/// That the engines' budget is spent.
fn spent_problem() -> (StatusCode, String) {
    problem(
        429,
        11,
        "The engines' budget is spent",
        "The tokens of `[context.budget]` are spent, counted over every request since the server started.",
        "No engine is asked.",
        "Translate it yourself, or have an admin raise `tokens` in `[context.budget]` and start the server again.",
    )
}

/// That no engine `nope` is.
fn unrouted() -> (StatusCode, String) {
    problem(
        400,
        8,
        "No such engine",
        "reef.toml has no engine `nope`; name the `id` of one of its `[[engine]]`s, `tm-exact` or `human`",
        UNDONE,
        "Name an engine `reef.toml` has, or none.",
    )
}

const GLOSSARY: &str = "[[term]]\nsource = \"Bye\"\nlocale.nl = { use = \"Doei\" }\n";

const MEMORY: &str = "{\"source\":\"Bye\",\"target\":\"Dag\",\"key\":\"farewell\",\"origin\":\"human\",\"state\":\"approved\",\"at\":\"2026-12-01T00:00:00Z\"}\n";

/// The project, its glossary and its memory.
fn project() -> Arc<FakeFiles> {
    files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (".reef/glossary.toml", GLOSSARY),
        (".reef/memory/en-nl.jsonl", MEMORY),
    ])
}

/// The server over `files`, by `reef.toml` with `more`, its one engine
/// answering `answers`, sending to `sent`.
fn served(
    files: &Arc<FakeFiles>,
    more: &str,
    answers: &[&'static str],
    sent: &Arc<Sent>,
) -> Server {
    costing(files, more, answers, 1, sent).0
}

/// The server, as [`served`], its engine's calls each costing `costs`, and
/// how many asks the engine had.
fn costing(
    files: &Arc<FakeFiles>,
    more: &str,
    answers: &[&'static str],
    costs: u64,
    sent: &Arc<Sent>,
) -> (Server, Arc<AtomicUsize>) {
    let mut server = server(config(&format!("{SCRIPTED}{more}")), files, sent);
    let asked = Arc::new(AtomicUsize::new(0));
    let scripted = Scripted {
        answers: Mutex::new(answers.iter().copied().collect()),
        asked: Arc::clone(&asked),
        costs,
    };
    server.engines = BTreeMap::from([("scripted".to_owned(), Box::new(scripted) as _)]);
    (server, asked)
}

/// `server` on the test host, asked by `who`.
fn hosted(server: Server, who: Person) -> TestHost<Server> {
    host(crate::app(server, None).unwrap().admitting(As(who)))
}

fn post(host: &TestHost<Server>, uri: &str, body: &str) -> (StatusCode, String) {
    ask(host, Method::POST, uri, body, &[])
}

#[test]
fn an_engine_is_asked_through_the_port_a_host_chose() {
    let scripted = Scripted {
        answers: Mutex::new(VecDeque::new()),
        asked: Arc::default(),
        costs: 0,
    };
    assert_eq!(
        (scripted.id(), scripted.kind(), scripted.version()),
        ("scripted", Kind::Llm, "1".to_owned())
    );
}

#[test]
fn beside_a_message_a_person_sees_its_terms_its_memory_and_where_the_code_uses_it() {
    let files = project();
    let mut server = served(&files, "", &[], &Arc::new(Sent::default()));
    server.code = Some(Arc::new(Scanned {
        usages: vec![Usage {
            key: Key::new("Bye"),
            file: "app/Bye.php".to_owned(),
            line: 3,
            call: "__".to_owned(),
            component: None,
            variables: Vec::new(),
        }],
        files: BTreeMap::from([("app/Bye.php".to_owned(), "<?php\n\n__('Bye');\n".to_owned())]),
    }));
    let host = hosted(server, person("ana", &[]));
    let uri = "/api/message/context?locale=nl&path=lang/nl.json&key=Bye";
    let (status, body) = ask(&host, Method::GET, uri, "", &[]);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, CONTEXT);
    // Without a scan, nothing says where the code uses it.
    let host = hosted(
        served(&files, "", &[], &Arc::new(Sent::default())),
        person("ana", &[]),
    );
    let (_, body) = ask(&host, Method::GET, uri, "", &[]);
    assert!(body.ends_with(r#""usages":[]}"#), "{body}");
    let (status, body) = ask(
        &host,
        Method::GET,
        "/api/message/context?locale=nl&path=lang/nl.json&key=Nope",
        "",
        &[],
    );
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(body.contains("REEF-SERVER-3"), "{body}");
    let (status, _) = ask(
        &host,
        Method::GET,
        "/api/message/context?locale=fr&path=lang/nl.json&key=Bye",
        "",
        &[],
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Nothing was written.
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    // A glossary that does not read is not passed over.
    let broken = files_of(&[
        ("lang/en.json", ENGLISH),
        (".reef/glossary.toml", "[[term]]\nsource = 1\n"),
    ]);
    let host = hosted(
        served(&broken, "", &[], &Arc::new(Sent::default())),
        person("ana", &[]),
    );
    let (status, body) = ask(&host, Method::GET, uri, "", &[]);
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(body.contains("REEF-SERVER-4"), "{body}");
}

#[test]
fn a_suggestion_is_held_to_the_checks_and_written_nowhere() {
    let suggested = |more: &str, answers: &[&'static str], body: &str| {
        let files = project();
        let host = hosted(
            served(&files, more, answers, &Arc::new(Sent::default())),
            person("ana", &["translator"]),
        );
        let answered = post(&host, "/api/message/suggest", body);
        assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
        assert_eq!(files.paths().len(), 4, "{:?}", files.paths());
        answered
    };
    let bye = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye"}"#;
    let paid = r#"{"locale":"nl","path":"lang/nl.json","key":"Paid on :date"}"#;
    assert_eq!(
        suggested("", &["Doei"], bye),
        (StatusCode::OK, r#"{"outcome":"proposed","engine":"scripted","texts":[{"when":"","text":"Doei"}],"warnings":[]}"#.to_owned())
    );
    // One that lost its placeholder, twice, fails, and is there to start from.
    assert_eq!(
        suggested("", &["Betaald", "Betaald"], paid),
        (StatusCode::OK, FAILED.to_owned())
    );
    // A person asked after it, the same.
    let human = "nl = [\"scripted\", \"human\"]\n";
    assert_eq!(
        suggested(human, &["Betaald", "Betaald"], paid),
        (StatusCode::OK, FAILED.to_owned())
    );
    // Asked again after one that failed, it may decline.
    let (_, declined) = suggested("", &["Betaald"], paid);
    assert!(
        declined.ends_with(
            r#""silent":[{"engine":"scripted","why":"it declined to translate this"}]}"#
        ),
        "{declined}"
    );
    // An engine with nothing to say leaves nothing to start from, and why it
    // said nothing is told, also where a person is asked after it.
    let nothing = r#"{"outcome":"failed","texts":null,"problems":[],"silent":[{"engine":"scripted","why":"it declined to translate this"}]}"#;
    for more in ["", human] {
        assert_eq!(
            suggested(more, &[], bye),
            (StatusCode::OK, nothing.to_owned())
        );
    }
    let person_alone = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","engine":"human"}"#;
    assert_eq!(
        suggested("", &[], person_alone),
        (StatusCode::OK, r#"{"outcome":"unasked"}"#.to_owned())
    );
    let spent = "[context.budget]\ntokens = 1\n";
    assert_eq!(suggested(spent, &["Doei"], bye), spent_problem());
    let nope = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","engine":"nope"}"#;
    assert_eq!(suggested("", &[], nope), unrouted());
    let (status, _) = suggested(
        "",
        &[],
        r#"{"locale":"nl","path":"lang/nl.json","key":"Nope"}"#,
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = suggested(
        "",
        &[],
        r#"{"locale":"fr","path":"lang/nl.json","key":"Bye"}"#,
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn why_an_engine_proposed_nothing_is_said_without_what_its_service_said() {
    let said = |what: &str| what.to_owned();
    let status = EngineError::Status {
        status: 401,
        said: said("key of ada@example.test"),
    };
    let over = EngineError::OverBudget { size: 2, most: 1 };
    for (error, why) in [
        (EngineError::Unanswered(said("x")), "it did not answer"),
        (status, "its service refused the request"),
        (
            EngineError::Malformed(said("x")),
            "it answered with something that is no translation",
        ),
        (
            EngineError::Refused(said("x")),
            "it declined to translate this",
        ),
        (EngineError::Truncated, "its answer was cut off"),
        (over, "the message is more than it may be sent at once"),
        (
            EngineError::Withheld,
            "the message holds something that is sent to no engine",
        ),
        (
            EngineError::Unsendable(said("x")),
            "the message cannot be written the way it reads one",
        ),
        (EngineError::Unready(said("x")), "it is not set up"),
        (EngineError::Queued, "a person is asked in its place"),
    ] {
        assert_eq!(super::silence(&error), why);
    }
    // No job was made of it.
    assert_eq!(super::suggestion(None), Ok(super::Suggestion::Unasked));
}

#[test]
fn many_messages_are_translated_again_by_a_job_the_request_queues() {
    let files = project();
    let sent = Arc::new(Sent::default());
    let host = hosted(
        served(&files, "", &[], &sent),
        person("ana", &["translator"]),
    );
    let again = r#"{"locale":"NL","messages":[{"path":"lang/nl.json","key":"Hello"},{"path":"lang/nl.json","key":"Bye"}]}"#;
    let (status, body) = post(&host, "/api/translate", again);
    assert_eq!(
        (status, body.as_str()),
        (
            StatusCode::ACCEPTED,
            r#"{"job":"d70d3259-e4e1-4b63-9c66-3cf4d73c4c04"}"#
        )
    );
    assert_eq!(
        *sent.sent.lock().unwrap(),
        [(
            "retranslations".to_owned(),
            "d70d3259-e4e1-4b63-9c66-3cf4d73c4c04".to_owned(),
            r#"{"locale":"nl","messages":[{"path":"lang/nl.json","key":"Hello"},{"path":"lang/nl.json","key":"Bye"}],"engine":null}"#.to_owned()
        )]
    );
    // Nothing is translated while the request waits.
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
}

#[test]
fn a_translation_again_is_asked_by_a_translator_of_named_messages() {
    let asked = |who: Person, body: &str, sent: Sent| {
        let files = project();
        let host = hosted(served(&files, "", &[], &Arc::new(sent)), who);
        post(&host, "/api/translate", body)
    };
    let hello = r#"{"locale":"nl","messages":[{"path":"lang/nl.json","key":"Hello"}]}"#;
    assert_eq!(
        asked(person("bo", &[]), hello, Sent::default()),
        problem(
            403,
            9,
            "Not a translator of the language",
            "The engines are asked for `nl` for a translator of it.",
            UNDONE,
            "Ask an admin of the language for a translator's role in it."
        )
    );
    assert_eq!(
        asked(
            person("bo", &["reviewer"]),
            r#"{"locale":"nl","messages":[]}"#,
            Sent::default()
        ),
        problem(
            400,
            10,
            "No message named",
            "The request names no message to translate again.",
            UNDONE,
            "Name each message by the path of its catalog and its key."
        )
    );
    let nope =
        r#"{"locale":"nl","messages":[{"path":"lang/nl.json","key":"Hello"}],"engine":"nope"}"#;
    assert_eq!(
        asked(person("bo", &["admin"]), nope, Sent::default()),
        unrouted()
    );
    let refused = Sent {
        refused: true,
        ..Sent::default()
    };
    let unjobbed = problem(
        503,
        6,
        "The run could not be queued",
        "The queue did not take the job.",
        "Nothing is translated.",
        "Ask again.",
    );
    assert_eq!(
        asked(person("bo", &["translator"]), hello, refused),
        unjobbed
    );
    let (status, _) = asked(
        person("bo", &["translator"]),
        r#"{"locale":"fr","messages":[]}"#,
        Sent::default(),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn a_job_without_a_random_id_is_not_queued() {
    let files = project();
    let mut server = served(&files, "", &[], &Arc::new(Sent::default()));
    server.random = Arc::new(lunarlight_testkit::FakeRandom::of(Vec::new()));
    let host = hosted(server, person("bo", &["translator"]));
    let hello = r#"{"locale":"nl","messages":[{"path":"lang/nl.json","key":"Hello"}]}"#;
    let (status, _) = post(&host, "/api/translate", hello);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

/// What `app`'s consumer of its translations again comes to with `json`.
fn delivered(app: &App<Server>, json: &str) -> Verdict {
    let queues = app.queues().unwrap();
    let name = QueueName::new("retranslations").unwrap();
    let delivery = Delivery::new(MessageId::new("job-1").unwrap(), json, 1);
    answered(queues.deliver(&name, delivery)).unwrap().unwrap()
}

const JOB: &str = r#"{"locale":"nl","messages":[{"path":"lang/nl.json","key":"Hello"},{"path":"lang/nl.json","key":"Bye"}],"engine":null}"#;

#[test]
fn a_job_writes_what_passed_the_checks_as_reef_translate_writes_it() {
    let files = project();
    let mut server = served(&files, "", &["Hoi", "Doei"], &Arc::new(Sent::default()));
    let kv = Arc::new(lunarlight_testkit::FakeKv::default());
    let notes = reef_store::Notes::new(
        Arc::clone(&kv) as crate::Store,
        reef_store::Space::new("app"),
    );
    server.notes = Some(notes.clone());
    let app = crate::app(server, None).unwrap();
    assert_eq!(delivered(&app, JOB), Verdict::Done);
    // Each translation it wrote is in its message's history.
    let sheet = reef_workflow::Sheet {
        path: "lang/nl.json".to_owned(),
        locale: "nl".parse().unwrap(),
    };
    let history = answered(notes.history(&sheet, &Key::new("Bye")))
        .unwrap()
        .unwrap();
    assert_eq!(
        history,
        [reef_store::Event {
            by: "engine:scripted".to_owned(),
            at: crate::testing::NOW.parse().unwrap(),
            state: "machine".to_owned(),
            wrote: true,
        }]
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hoi\",\n    \"Bye\": \"Doei\"\n}\n"
    );
    assert_eq!(
        text(&files, ".reef/state/nl/lang/nl.json.jsonl").unwrap(),
        // A blank line between two records, so that git merges a change to
        // each on its own.
        concat!(
            r#"{"key":"Bye","state":"machine","fingerprint":"aa352e2547215cf545151ce601c30056","by":"engine:scripted","text":"12dd53793a591f88deb36933b2c4ad24","at":"2026-12-24T10:00:00Z"}"#,
            "\n\n",
            r#"{"key":"Hello","state":"machine","fingerprint":"87f093923b17e8e746d700bd09ec1f68","by":"engine:scripted","text":"055556295f35c78f0d8231242570f97f","at":"2026-12-24T10:00:00Z"}"#,
            "\n"
        )
    );
}

#[test]
fn a_job_keeps_no_history_of_what_it_did_not_write_nor_without_a_store() {
    // Both answers lack `:date`, so neither is written.
    let paid = r#"{"locale":"nl","messages":[{"path":"lang/nl.json","key":"Paid on :date"}],"engine":null}"#;
    let files = project();
    let mut server = served(
        &files,
        "",
        &["Betaald", "Betaald"],
        &Arc::new(Sent::default()),
    );
    let kv = Arc::new(lunarlight_testkit::FakeKv::default());
    let notes = reef_store::Notes::new(kv as crate::Store, reef_store::Space::new("app"));
    server.notes = Some(notes.clone());
    let app = crate::app(server, None).unwrap();
    assert_eq!(delivered(&app, paid), Verdict::Done);
    let sheet = reef_workflow::Sheet {
        path: "lang/nl.json".to_owned(),
        locale: "nl".parse().unwrap(),
    };
    let history = answered(notes.history(&sheet, &Key::new("Paid on :date")));
    assert_eq!(history.unwrap().unwrap(), []);
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    // Without a store, what passes is written all the same.
    let server = served(&files, "", &["Hoi", "Doei"], &Arc::new(Sent::default()));
    let app = crate::app(server, None).unwrap();
    assert_eq!(delivered(&app, JOB), Verdict::Done);
    assert!(text(&files, "lang/nl.json").unwrap().contains("Doei"));
}

#[test]
fn a_job_that_cannot_be_done_now_is_tried_again_and_one_that_never_can_is_set_aside() {
    let name = |verdict: Verdict| match verdict {
        Verdict::Aside(aside) => format!("aside: {}", aside.reason()),
        other => other.name().to_owned(),
    };
    let job = |files: Arc<dyn lunarlight_files::DynFiles + Send>, json: &str| {
        let fake = project();
        let mut server = served(&fake, "", &["Hoi", "Doei"], &Arc::new(Sent::default()));
        server.files = files;
        name(delivered(&crate::app(server, None).unwrap(), json))
    };
    let fake = project();
    assert_eq!(
        job(Arc::new(Meddled(Arc::clone(&fake), "lang/nl.json")), JOB),
        "again"
    );
    assert_eq!(
        job(Arc::new(Unwritable(project(), "lang/nl.json")), JOB),
        "again"
    );
    let unrouted = JOB.replace("null", "\"nope\"");
    assert_eq!(job(project(), &unrouted), "again");
    let elsewhere = JOB.replace("\"nl\"", "\"fr\"");
    assert_eq!(job(project(), &elsewhere), "aside: no such language");
    for (unfit, why) in [
        (r#"{"locale":"nl"}"#, "it has no messages"),
        (r#"{"messages":[]}"#, "it has no locale"),
        (
            r#"{"locale":"nl","messages":[{"key":"Hello"}]}"#,
            "it has no path",
        ),
    ] {
        assert_eq!(
            job(project(), unfit),
            format!("aside: the value is not a message its queue takes: {why}")
        );
    }
}

#[test]
fn only_a_translator_of_the_language_has_the_engines_asked() {
    let files = project();
    let (server, asked) = costing(&files, "", &["Doei"], 1, &Arc::new(Sent::default()));
    let host = hosted(server, person("vi", &[]));
    let bye = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye"}"#;
    let (status, body) = post(&host, "/api/message/suggest", bye);
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("REEF-SERVER-9"), "{body}");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[test]
fn every_request_is_held_to_one_budget_and_a_kept_answer_is_not_paid_again() {
    let bye = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye"}"#;
    let paid = r#"{"locale":"nl","path":"lang/nl.json","key":"Paid on :date"}"#;
    let budget = "[context.budget]\ntokens = 120\n";
    let proposed = r#"{"outcome":"proposed","engine":"scripted","texts":[{"when":"","text":"Doei"}],"warnings":[]}"#;
    // The first call costs 100 of 120: what is left pays for no other.
    let files = project();
    let (server, asked) = costing(
        &files,
        budget,
        &["Doei", "Betaald"],
        100,
        &Arc::new(Sent::default()),
    );
    let host = hosted(server, person("ana", &["translator"]));
    assert_eq!(
        post(&host, "/api/message/suggest", bye),
        (StatusCode::OK, proposed.to_owned())
    );
    assert_eq!(post(&host, "/api/message/suggest", paid), spent_problem());
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    // What was answered is kept, and asked again costs nothing.
    assert_eq!(
        post(&host, "/api/message/suggest", bye),
        (StatusCode::OK, proposed.to_owned())
    );
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    // A call that cost more than all of it leaves nothing to ask with.
    let (server, asked) = costing(&files, budget, &["Doei"], 200, &Arc::new(Sent::default()));
    let host = hosted(server, person("ana", &["translator"]));
    assert_eq!(
        post(&host, "/api/message/suggest", bye),
        (StatusCode::OK, proposed.to_owned())
    );
    assert_eq!(post(&host, "/api/message/suggest", paid), spent_problem());
    let again = r#"{"locale":"nl","messages":[{"path":"lang/nl.json","key":"Hello"}]}"#;
    assert_eq!(post(&host, "/api/translate", again), spent_problem());
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

/// A project of two languages in one file, `Bye` in the memory in Dutch
/// alone, its engine answering `answers`.
fn in_one_file(answers: &[&'static str]) -> (Server, Arc<FakeFiles>) {
    let text = format!(
        "[project]\nsource = \"en\"\nlocales = [\"de\", \"nl\"]\n\n\
         [[catalog]]\nformat = \"xcstrings\"\npath = \"App/L.xcstrings\"\n{SCRIPTED}"
    );
    let strings = r#"{
  "sourceLanguage" : "en",
  "strings" : {
    "Bye" : {
      "localizations" : {
        "en" : {
          "stringUnit" : {
            "state" : "translated",
            "value" : "Bye"
          }
        }
      }
    }
  },
  "version" : "1.0"
}
"#;
    let files = files(&[
        ("App/L.xcstrings", strings),
        (".reef/memory/en-nl.jsonl", MEMORY),
    ]);
    let mut server = served(&files, "", answers, &Arc::new(Sent::default()));
    server.config = reef_config::read("reef.toml", &text).unwrap();
    (server, files)
}

#[test]
fn of_two_languages_in_one_file_the_one_asked_for_is_answered() {
    let host = hosted(in_one_file(&[]).0, person("ana", &["translator"]));
    let uri = "/api/message/context?locale=nl&path=App/L.xcstrings&key=Bye";
    let (status, body) = ask(&host, Method::GET, uri, "", &[]);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(r#""translation":[{"text":"Dag"}]"#), "{body}");
    let bye = r#"{"locale":"nl","path":"App/L.xcstrings","key":"Bye","engine":"tm-exact"}"#;
    assert_eq!(
        post(&host, "/api/message/suggest", bye),
        (StatusCode::OK, r#"{"outcome":"proposed","engine":"tm-exact","texts":[{"when":"","text":"Dag"}],"warnings":[]}"#.to_owned())
    );
    // A job writes the language it is of, and no other.
    let (server, files) = in_one_file(&["Doei", "Tschüss"]);
    let app = crate::app(server, None).unwrap();
    let job =
        r#"{"locale":"nl","messages":[{"path":"App/L.xcstrings","key":"Bye"}],"engine":null}"#;
    assert_eq!(delivered(&app, job), Verdict::Done);
    let written = text(&files, "App/L.xcstrings").unwrap();
    assert!(written.contains("\"nl\""), "{written}");
    assert!(!written.contains("\"de\""), "{written}");
}

#[test]
fn a_message_that_is_translated_is_helped_with_as_one_that_is_not() {
    let files = project();
    // An engine is given less than a person is shown.
    let mut server = served(
        &files,
        "[context]\nlevel = 0\n",
        &["Hoi"],
        &Arc::new(Sent::default()),
    );
    let usage = |key: &str| Usage {
        key: Key::new(key),
        file: "app/Hello.php".to_owned(),
        line: 1,
        call: "__".to_owned(),
        component: None,
        variables: Vec::new(),
    };
    server.code = Some(Arc::new(Scanned {
        usages: vec![usage("Hello")],
        files: BTreeMap::from([("app/Hello.php".to_owned(), "__('Hello');\n".to_owned())]),
    }));
    let host = hosted(server, person("ana", &["translator"]));
    let uri = "/api/message/context?locale=nl&path=lang/nl.json&key=Hello";
    let (status, body) = ask(&host, Method::GET, uri, "", &[]);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(r#""file":"app/Hello.php""#), "{body}");
    let hello = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello"}"#;
    let (status, body) = post(&host, "/api/message/suggest", hello);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(r#""text":"Hoi""#), "{body}");
}

#[test]
fn a_job_whose_files_are_not_written_says_which_and_why() {
    use reef_engines::project::Uncommitted;
    let path = "lang/nl.json".to_owned();
    assert_eq!(
        super::unwritten(&Uncommitted::Changed(path.clone())),
        "`lang/nl.json` changed while the engines were asked"
    );
    let why = "read-only".to_owned();
    assert_eq!(
        super::unwritten(&Uncommitted::Unwritten { path, why }),
        "`lang/nl.json` could not be written"
    );
}
