//! Every route over the store, as over the files: what it answers, what it
//! writes, and what two servers of one store come to.

use std::sync::{Arc, Mutex};

use http::{Method, StatusCode};
use lunarlight_moth::TestHost;
use lunarlight_store::{Kv, Pair, Stamped, StoreError, Versionstamp};
use lunarlight_testkit::{FakeClock, FakeFiles, FakeKv, answered};
use reef_config::Config;
use reef_model::{Key, Message, Syntax};
use reef_store::{Edit, Held, Hybrid, Kind, Sheets, Space, StoreLedger, View};
use reef_workflow::{By, Change, Ledger as _, Sheet, Sidecar, Standing};

use crate::testing::{
    As, CHANGING, DUTCH, ENGLISH, NOW, Sent, UNDONE, ask, config, files, host, person, problem,
    seen, server, text, unwritable,
};
use crate::{Server, Store};

pub(crate) const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";
const MEMORY: &str = ".reef/memory/en-nl.jsonl";
const QUEUE: &str = "/api/queue?locale=nl";
const STALE: &str = r#"{"outcome":"refused","why":"stale","what":"it changed since it was read","todo":"read it again, and make the change to what it is now"}"#;

pub(crate) fn space() -> Space {
    Space::new("app")
}

/// The settings of a project of `truth`, with `more`.
pub(crate) fn of(truth: &str, more: &str) -> Config {
    let mut config = config(more);
    config.truth = match truth {
        "store" => reef_config::Truth::Store,
        "hybrid" => reef_config::Truth::Hybrid,
        _ => reef_config::Truth::Files,
    };
    config
}

pub(crate) fn nl() -> Sheet {
    Sheet {
        path: "lang/nl.json".to_owned(),
        locale: "nl".parse().unwrap(),
    }
}

/// The project's files, `more` among them.
pub(crate) fn project(more: &[(&str, &str)]) -> Arc<FakeFiles> {
    let mut all = vec![("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)];
    all.extend(more);
    files(&all)
}

/// Puts what `files` hold in `kv`, as `reef import` and `reef sync` do.
pub(crate) fn fill(config: &Config, files: &FakeFiles, kv: &FakeKv) {
    let (paths, clock) = (files.paths(), FakeClock::at(NOW.parse().unwrap()));
    if config.truth == reef_config::Truth::Hybrid {
        let hybrid = Hybrid::new(config, files, kv, space());
        answered(hybrid.sync(&paths, &clock, false)).unwrap();
        return;
    }
    let from = (files, kv, &space());
    let imported = answered(reef_store::import(config, from, &paths, &clock)).unwrap();
    assert_eq!(imported.failed, []);
}

/// The server over `kv` and `files`, asked by `who`.
pub(crate) fn over(
    config: Config,
    files: &Arc<FakeFiles>,
    kv: Store,
    who: reef_workflow::Person,
) -> TestHost<Server> {
    let mut server = server(config, files, &Arc::new(Sent::default()));
    server.store = Some((kv, space()));
    host(crate::app(server, None).unwrap().before(As(who)))
}

pub(crate) fn ana() -> reef_workflow::Person {
    person("ana", &["admin"])
}

/// A project of `truth`, its store filled, and whoever serves it.
pub(crate) fn served(truth: &str) -> (TestHost<Server>, Arc<FakeFiles>, Arc<FakeKv>) {
    let (files, kv) = (project(&[]), Arc::new(FakeKv::default()));
    let config = of(truth, "");
    fill(&config, &files, &kv);
    let host = over(config, &files, Arc::clone(&kv) as Store, ana());
    (host, files, kv)
}

pub(crate) fn get(host: &TestHost<Server>, uri: &str) -> (StatusCode, String) {
    ask(host, Method::GET, uri, "", &[])
}

pub(crate) fn put(host: &TestHost<Server>, body: &str) -> (StatusCode, String) {
    ask(host, Method::PUT, "/api/message", body, &[])
}

/// `key` saved as `text`, at the version it is at now.
pub(crate) fn save(host: &TestHost<Server>, key: &str, text: &str) -> String {
    let texts = format!(r#"[{{"when":"","text":"{text}"}}]"#);
    let body = format!(r#"{{"locale":"nl","path":"lang/nl.json","key":"{key}","texts":{texts}}}"#);
    seen(host, &body)
}

/// What the store holds of `key` in Dutch, and what it records of it.
pub(crate) fn stored(kv: &FakeKv, key: &str) -> (Option<String>, Option<Standing>) {
    let (sheets, ledger) = (Sheets::new(kv, space()), StoreLedger::new(kv, space()));
    let messages = answered(sheets.read(&nl())).unwrap().unwrap().messages;
    let kept = answered(ledger.read(&nl())).unwrap().unwrap();
    let key = Key::new(key);
    let text = messages.get(&key);
    (
        text.map(|held| held.message.variants[0].text.clone()),
        kept.standings.get(&key).cloned(),
    )
}

pub(crate) fn held(text: &str) -> Held {
    Held {
        message: Message::new(Syntax::Plain, text),
        description: None,
    }
}

/// Has the store hold `now` of `key` in Dutch.
pub(crate) fn keep(kv: &FakeKv, key: &str, now: &str) {
    let edit = Edit {
        key: Key::new(key),
        was: stored(kv, key).0.map(|was| held(&was)),
        now: Some(held(now)),
    };
    let sheets = Sheets::new(kv, space());
    answered(sheets.write(&nl(), &[edit])).unwrap().unwrap();
}

/// Has the store record that `key` stands in `state`, as Cy moved it, with
/// the text `text`.
pub(crate) fn stand(kv: &FakeKv, key: &str, state: &str, text: &str) {
    let change = Change {
        key: Key::new(key),
        was: stored(kv, key).1.into_iter().collect(),
        now: Some(standing(state, "cy", text)),
    };
    let ledger = StoreLedger::new(kv, space());
    answered(ledger.write(&nl(), &[change])).unwrap().unwrap();
}

pub(crate) fn standing(state: &str, by: &str, text: &str) -> Standing {
    Standing {
        state: reef_model::State::new(state),
        by: Some(By::Person(by.to_owned())),
        text: Some(reef_model::Fingerprint::of_message(&held(text).message)),
        ..Standing::missing()
    }
}

/// Everything `kv` holds.
pub(crate) fn all(kv: &FakeKv) -> Vec<(Vec<String>, Vec<u8>)> {
    let pairs = answered(kv.list(&[])).unwrap().unwrap();
    let pairs = pairs.into_iter();
    pairs.map(|pair| (pair.key, pair.value)).collect()
}

#[test]
fn every_route_answers_over_the_store_as_it_does_over_the_files() {
    for truth in ["store", "hybrid"] {
        let (stored, checkout, kv) = served(truth);
        let (plain, files, _) = served("files");
        // What the checkout says from here on is nobody's to read.
        let old = "{\n    \"Hello\": \"Oud\"\n}\n";
        let path = lunarlight_files::Below::new("lang/nl.json").unwrap();
        let shared = lunarlight_files::Kept::SHARED;
        checkout.hold_file(&path, old.as_bytes(), shared).unwrap();
        let reads = [
            "/api/project",
            QUEUE,
            "/api/queue?locale=nl&state=machine",
            "/api/message?locale=nl&path=lang/nl.json&key=Hello",
            "/api/message?locale=nl&path=lang/nl.json&key=Bye",
            "/api/message/context?locale=nl&path=lang/nl.json&key=Bye",
            "/api/message/comments?locale=nl&path=lang/nl.json&key=Bye",
            "/api/message/history?locale=nl&path=lang/nl.json&key=Bye",
            "/api/conflicts?locale=nl",
        ];
        let same = |method: Method, uri: &str, body: &str| {
            let answers = [&stored, &plain].map(|host| ask(host, method.clone(), uri, body, &[]));
            assert_eq!(answers[0], answers[1], "{truth}: {uri} {body}");
            answers[0].0
        };
        let read = || {
            for uri in reads {
                assert_eq!(same(Method::GET, uri, ""), StatusCode::OK);
            }
        };
        read();
        for (method, uri, body) in CHANGING {
            let method: Method = method.parse().unwrap();
            // Without the version it saw, an edit is stale over both.
            same(method.clone(), uri, body);
            if ["/api/message", "/api/message/move"].contains(&uri) {
                let status = same(method, uri, &seen(&stored, body));
                assert_eq!(status, StatusCode::OK, "{uri}");
            }
        }
        // A translation that fails the checks, and one nobody may make.
        let paid = save(&stored, "Paid on :date", "Betaald");
        let status = same(Method::PUT, "/api/message", &paid);
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let nowhere = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"missing"}"#;
        let nowhere = seen(&stored, nowhere);
        let status = same(Method::POST, "/api/message/move", &nowhere);
        assert_eq!(status, StatusCode::FORBIDDEN);
        read();

        // The store has what the files have, and the checkout what it had.
        let config = reef_store::believed(&of(truth, ""));
        let locales = ["nl".parse().unwrap()];
        let from = (&checkout, &kv, &space());
        let view = answered(View::read(&config, from, &checkout.paths(), &locales));
        let view = view.unwrap().unwrap();
        let shown = |path: &str| view.instead()[path].clone().map(String::from_utf8);
        let record = shown(SIDECAR).unwrap().unwrap();
        assert_eq!(Some(record), text(&files, SIDECAR), "{truth}");
        let messages = shown("lang/nl.json").unwrap().unwrap();
        assert_eq!(Some(messages), text(&files, "lang/nl.json"), "{truth}");
        assert_eq!(text(&checkout, "lang/nl.json").unwrap(), old);
        // What was learned is in the project's memory in every truth.
        assert_eq!(text(&checkout, MEMORY), text(&files, MEMORY));
        assert!(text(&files, MEMORY).unwrap().contains("Doei"));
    }
}

#[test]
fn a_text_nothing_is_recorded_of_is_untracked_whatever_its_file_says() {
    let po = |text: &str| format!("msgid \"Hello\"\nmsgstr \"{text}\"\n");
    let files = files(&[("po/en.po", &po("Hello")), ("po/nl.po", &po("Hallo"))]);
    let toml = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"store\"\n\n\
                [[catalog]]\nformat = \"po\"\npath = \"po/{locale}.po\"\n\n\
                [workflow]\npreset = \"standard\"\n";
    let config = reef_config::read("reef.toml", toml).unwrap();
    let kv = Arc::new(FakeKv::default());
    let sheets = Sheets::new(&kv, space());
    for (path, locale, text) in [("po/en.po", "en", "Hello"), ("po/nl.po", "nl", "Hallo")] {
        let sheet = Sheet {
            path: path.to_owned(),
            locale: locale.parse().unwrap(),
        };
        let edit = Edit {
            key: Key::new("Hello"),
            was: None,
            now: Some(held(text)),
        };
        answered(sheets.write(&sheet, &[edit])).unwrap().unwrap();
    }
    let untracked = config
        .workflow
        .get(&"nl".parse().unwrap())
        .untracked
        .clone();
    let host = over(config, &files, kv as Store, ana());
    let (status, body) = get(&host, QUEUE);
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains(&format!(r#""translation":"Hallo","state":"{untracked}""#)),
        "{body}"
    );
}

fn unfilled(command: &str) -> (StatusCode, String) {
    problem(
        409,
        20,
        "The store holds no message yet",
        "The store holds none of the project's messages yet, so there is nothing to show.",
        UNDONE,
        &format!(
            "Run `{command}` where the project is checked out, with the store this server has."
        ),
    )
}

#[test]
fn a_store_nobody_filled_yet_is_said_and_not_shown_as_an_empty_queue() {
    for (truth, command) in [("store", "reef import"), ("hybrid", "reef sync")] {
        let (files, kv) = (project(&[]), Arc::new(FakeKv::default()));
        let host = over(of(truth, ""), &files, Arc::clone(&kv) as Store, ana());
        assert_eq!(get(&host, QUEUE), unfilled(command));
        let body = save(&host, "Bye", "Doei");
        assert_eq!(put(&host, &body), unfilled(command));
        assert_eq!(all(&kv), []);
        // Filled, it is served without a restart.
        fill(&of(truth, ""), &files, &kv);
        assert_eq!(get(&host, QUEUE).0, StatusCode::OK);
    }
}

#[test]
fn a_store_a_worker_fills_by_itself_is_waited_for() {
    for truth in ["store", "hybrid"] {
        let mut config = of(truth, TWO);
        config.layer = reef_config::Layer::Serverless;
        config.store.sync_minutes = Some(7);
        let (files, kv) = (project(&[]), Arc::new(FakeKv::default()));
        let host = over(config.clone(), &files, Arc::clone(&kv) as Store, ana());
        let waited = |every: &str| {
            problem(
                409,
                20,
                "The store holds no message yet",
                "The store holds none of the project's messages yet, so there is nothing to show.",
                UNDONE,
                &format!(
                    "Reef puts them there by itself, every {every}: wait for that. Where it stays so, \
                 whoever runs the server reads why in its log."
                ),
            )
        };
        assert_eq!(get(&host, QUEUE), waited("7 minutes"));
        config.store.sync_minutes = Some(1);
        let host = over(config.clone(), &files, Arc::clone(&kv) as Store, ana());
        assert_eq!(get(&host, QUEUE), waited("minute"));
        fill(&config, &files, &kv);
        let more = lunarlight_files::Below::new("more/en.json").unwrap();
        let held = files.hold_file(&more, b"{\"a\": \"A\"}", lunarlight_files::Kept::SHARED);
        held.unwrap();
        let (status, body) = get(&host, QUEUE);
        assert_eq!(status, StatusCode::OK);
        let said = "the store holds no message of it; Reef puts them there by itself, as it next \
                    reads the files";
        assert!(body.contains(said), "{body}");
    }
}

/// A checkout that has read `held` of `files` already, and is asked for no more.
struct Near {
    files: Arc<FakeFiles>,
    held: Mutex<Vec<String>>,
}

impl crate::Checkout for Near {
    fn paths(&self) -> impl Future<Output = Result<Vec<String>, crate::Unlisted>> + Send {
        std::future::ready(Ok(self.files.paths()))
    }

    fn together(
        &self,
        paths: &[String],
    ) -> impl Future<Output = reef_engines::project::Instead> + Send {
        self.held.lock().unwrap().extend_from_slice(paths);
        let held = paths.iter().map(|path| {
            let text = text(&self.files, path);
            (path.clone(), text.map(String::into_bytes))
        });
        std::future::ready(held.collect())
    }

    async fn commit(
        &self,
        written: &[reef_engines::project::Written],
        _: &By,
    ) -> Result<(), reef_engines::project::Uncommitted> {
        reef_engines::project::commit(&self.files, written).await
    }
}

#[test]
fn a_store_is_shown_by_files_read_together_and_they_are_still_the_checkouts() {
    let (files, kv) = (project(&[]), Arc::new(FakeKv::default()));
    let config = of("store", "");
    fill(&config, &files, &kv);
    let mut server = server(config, &files, &Arc::new(Sent::default()));
    let near = Arc::new(Near {
        files: Arc::clone(&files),
        held: Mutex::default(),
    });
    server.checkout = Arc::clone(&near) as _;
    server.store = Some((Arc::clone(&kv) as Store, space()));
    let host = host(crate::app(server, None).unwrap().before(As(ana())));
    assert_eq!(
        put(&host, &save(&host, "Bye", "Tot ziens")).0,
        StatusCode::OK
    );
    assert_eq!(stored(&kv, "Bye").0.as_deref(), Some("Tot ziens"));
    // The catalog is the store's, and the memory still the checkout's.
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    assert!(text(&files, MEMORY).unwrap().contains("Tot ziens"));
    let held = near.held.lock().unwrap();
    for path in ["lang/en.json", "lang/nl.json", MEMORY] {
        assert!(held.contains(&path.to_owned()), "{held:?}");
    }
}

#[test]
fn a_project_in_a_store_is_not_served_where_there_is_none() {
    let refused = problem(
        501,
        19,
        "Not served in this truth",
        "The project's messages are in a store, and this server has none.",
        UNDONE,
        r#"Serve the project with `reef serve`, which has one, or set `truth = \"files\"`."#,
    );
    for truth in ["store", "hybrid"] {
        let files = project(&[]);
        let server = server(of(truth, ""), &files, &Arc::new(Sent::default()));
        let host = host(crate::app(server, None).unwrap().before(As(ana())));
        assert_eq!(get(&host, QUEUE), refused, "{truth}");
        let suggest = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello"}"#;
        let asked = ask(&host, Method::POST, "/api/message/suggest", suggest, &[]);
        assert_eq!(asked, refused, "{truth}");
        assert_eq!(put(&host, &save(&host, "Hello", "Hoi")), refused, "{truth}");
        assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    }
    let files = project(&[]);
    let server = server(of("hybrid", ""), &files, &Arc::new(Sent::default()));
    let host = host(crate::app(server, None).unwrap().before(As(ana())));
    assert_eq!(get(&host, "/api/conflicts?locale=nl"), refused);
}

const TWO: &str = "[[catalog]]\nformat = \"laravel-json\"\npath = \"more/{locale}.json\"\n";

#[test]
fn a_catalog_the_store_does_not_show_is_named_beside_the_queue() {
    for (truth, command) in [("store", "reef import"), ("hybrid", "reef sync")] {
        let (files, kv) = (project(&[]), Arc::new(FakeKv::default()));
        let config = of(truth, TWO);
        fill(&config, &files, &kv);
        let more = lunarlight_files::Below::new("more/en.json").unwrap();
        files
            .hold_file(&more, b"{\"New\": \"New\"}", lunarlight_files::Kept::SHARED)
            .unwrap();
        let host = over(config, &files, Arc::clone(&kv) as Store, ana());
        let queue = |host: &TestHost<Server>| -> serde_json::Value {
            serde_json::from_str(&get(host, QUEUE).1).unwrap()
        };
        let listed = queue(&host);
        assert_eq!(listed["messages"].as_array().unwrap().len(), 3);
        assert_eq!(
            listed["unkept"],
            serde_json::json!([{
                "path": "more/en.json",
                "what": format!("the store holds no message of it; `{command}` puts them there"),
            }])
        );
        let key = space().sheet(
            Kind::Sheet,
            &Sheet {
                path: "more/en.json".to_owned(),
                locale: "en".parse().unwrap(),
            },
        );
        let damaged = answered(kv.set_if(&key, b"{".to_vec(), None)).unwrap();
        assert!(damaged.unwrap().is_some());
        let what = queue(&host)["unkept"][0]["what"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(what.starts_with("the store does not show it: "), "{what}");
    }
}

/// What is done before one of a store's writes: it is refused where that says
/// so.
type Before = Box<dyn FnOnce(&FakeKv) -> Result<(), StoreError> + Send>;

/// A store that another server writes to, or that goes away, just before one
/// of its writes.
pub(crate) struct Between {
    kv: Arc<FakeKv>,
    before: Mutex<Option<(usize, Before)>>,
}

impl Between {
    /// One that does `before` once `writes` were made.
    pub(crate) fn after(
        kv: &Arc<FakeKv>,
        writes: usize,
        before: impl FnOnce(&FakeKv) -> Result<(), StoreError> + Send + 'static,
    ) -> Store {
        Arc::new(Self {
            kv: Arc::clone(kv),
            before: Mutex::new(Some((writes, Box::new(before)))),
        })
    }

    fn write(&self) -> Result<(), StoreError> {
        let mut before = self.before.lock().unwrap();
        match before.take() {
            Some((0, done)) => done(&self.kv),
            Some((left, done)) => {
                *before = Some((left - 1, done));
                Ok(())
            }
            None => Ok(()),
        }
    }
}

impl Kv for Between {
    async fn get(&self, key: &[String]) -> Result<Option<Stamped>, StoreError> {
        self.kv.get(key).await
    }

    async fn set_if(
        &self,
        key: &[String],
        value: Vec<u8>,
        expected: Option<Versionstamp>,
    ) -> Result<Option<Versionstamp>, StoreError> {
        self.write()?;
        self.kv.set_if(key, value, expected).await
    }

    async fn delete_if(&self, key: &[String], expected: Versionstamp) -> Result<bool, StoreError> {
        self.write()?;
        self.kv.delete_if(key, expected).await
    }

    async fn list(&self, prefix: &[String]) -> Result<Vec<Pair>, StoreError> {
        self.kv.list(prefix).await
    }
}

#[test]
fn of_two_edits_at_once_the_second_is_stale_and_the_first_stays() {
    let (_, files, kv) = served("store");
    let meddled = Between::after(&kv, 0, |kv| {
        keep(kv, "Hello", "Hoi");
        stand(kv, "Hello", "reviewed", "Hoi");
        Ok(())
    });
    let host = over(of("store", ""), &files, meddled, ana());
    let late = save(&host, "Hello", "Dag");
    assert_eq!(put(&host, &late), (StatusCode::CONFLICT, STALE.to_owned()));
    let (text_now, stands) = stored(&kv, "Hello");
    assert_eq!(text_now.as_deref(), Some("Hoi"));
    assert_eq!(stands, Some(standing("reviewed", "cy", "Hoi")));
    // Nothing was learned of what was not written, and nothing is said to have
    // been done.
    assert_eq!(text(&files, MEMORY), None);
    let history = "/api/message/history?locale=nl&path=lang/nl.json&key=Hello";
    assert_eq!(get(&host, history).1, "[]");
}

#[test]
fn an_edit_stopped_between_a_message_and_its_record_is_said_and_approves_nothing() {
    let (host, files, kv) = served("store");
    let approve = r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"reviewed"}"#;
    let (status, body) = ask(
        &host,
        Method::POST,
        "/api/message/move",
        &seen(&host, approve),
        &[],
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    // The message is written, and then the store is away for good.
    let away = |_: &FakeKv| Err(StoreError::refused("postgres://reef:s3cret@db"));
    let stopped = over(of("store", ""), &files, Between::after(&kv, 1, away), ana());
    let body = save(&stopped, "Bye", "Doei");
    let unsaved = problem(
        503,
        14,
        "The store failed",
        "The store did not say that it took the edit.",
        "It may be made, or its text alone, which nobody approved then.",
        "Read the message again, and make the edit only where it is not there.",
    );
    assert_eq!(put(&stopped, &body), unsaved);
    // It was taken back, as the store was there again.
    assert_eq!(stored(&kv, "Bye"), (None, None));

    // Stopped for good, as a process is that ends there.
    keep(&kv, "Hello", "Hoi");
    let shown = get(&host, "/api/message?locale=nl&path=lang/nl.json&key=Hello").1;
    assert!(shown.contains(r#""text":"Hoi""#), "{shown}");
    assert!(shown.contains(r#""state":"machine""#), "{shown}");
}

#[test]
fn what_the_memory_cannot_be_told_is_left_out_and_the_edit_stands() {
    let (host, files, kv) = served("store");
    unwritable(&files, MEMORY);
    let (status, body) = put(&host, &save(&host, "Bye", "Doei"));
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(stored(&kv, "Bye").0.as_deref(), Some("Doei"));
}

#[test]
fn a_store_that_is_away_is_said_without_what_it_says() {
    let down = || StoreError::unavailable("postgres://reef:s3cret@db");
    let (host, _, kv) = served("store");
    kv.fail_next(down());
    let failed = problem(
        503,
        14,
        "The store failed",
        "The store did not answer, or what it holds does not read.",
        UNDONE,
        "Ask again; where it fails again, see to the store.",
    );
    assert_eq!(get(&host, QUEUE), failed);
    assert_eq!(get(&host, QUEUE).0, StatusCode::OK);
}

#[test]
fn a_key_the_store_records_twice_is_settled_in_the_store() {
    let (host, files, kv) = served("store");
    let line = |state: &str, by: &str| {
        let change = Change {
            key: Key::new("Hello"),
            was: Vec::new(),
            now: Some(standing(state, by, "Hallo")),
        };
        Sidecar::parse("").unwrap().write(&[change])
    };
    let twice = line("machine", "bo") + &line("reviewed", "cy");
    let key = space().sheet(Kind::Ledger, &nl());
    let put = answered(kv.set_if(&key, twice.into_bytes(), None)).unwrap();
    assert!(put.unwrap().is_some());
    let (_, listed) = get(&host, "/api/conflicts?locale=nl");
    let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
    let id = listed[0]["choices"][1]["id"].as_str().unwrap();
    let body = format!(r#"{{"locale":"nl","path":"lang/nl.json","key":"Hello","choice":"{id}"}}"#);
    assert_eq!(
        ask(&host, Method::POST, "/api/conflicts/settle", &body, &[]),
        (StatusCode::OK, r#"{"state":"reviewed"}"#.to_owned())
    );
    assert_eq!(
        stored(&kv, "Hello").1,
        Some(standing("reviewed", "cy", "Hallo"))
    );
    assert_eq!(text(&files, SIDECAR), None);
}

#[test]
fn a_mode_is_read_as_its_settings_say() {
    let files = project(&[]);
    for (truth, record) in [("files", false), ("store", true), ("hybrid", true)] {
        let server = server(of(truth, ""), &files, &Arc::new(Sent::default()));
        let config = super::settings(&server, server.config.clone());
        let believed = config.states.authority != server.config.states.authority;
        assert_eq!(believed, record, "{truth}");
    }
}
