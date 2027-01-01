//! What the tests of each module share: a project, the server over it, and
//! a request answered.

use std::sync::{Arc, Mutex};

use http::{Method, Request, StatusCode};
use lunarlight_files::{Below, Files as _, FilesError, FilesErrorKind, Kept};
use lunarlight_moth::{App, TestHost};
use lunarlight_queue::{Envelope, Message, Outgoing, Queue, QueueName, Sender, SenderError};
use lunarlight_testkit::{Fails, FakeClock, FakeFiles, answered};
use reef_config::Config;
use reef_engines::project::{Instead, Uncommitted, Written};
use reef_workflow::By;

use crate::{Checkout, Server, Unlisted};

/// The port `reef edit` listens on in these tests.
pub(crate) const PORT: u16 = 7341;

/// Where it is reached.
pub(crate) const HOST: &str = "127.0.0.1:7341";

/// A page it serves.
pub(crate) const ORIGIN: &str = "http://127.0.0.1:7341";

pub(crate) const NOW: &str = "2026-12-24T10:00:00Z";

pub(crate) const ENGLISH: &str = "{\n    \"Hello\": \"Hello\",\n    \"Paid on :date\": \"Paid on :date\",\n    \"Bye\": \"Bye\"\n}\n";
pub(crate) const DUTCH: &str = "{\n    \"Hello\": \"Hallo\"\n}\n";

/// Every route a page changes anything through, or has a text looked at, with
/// a body it takes.
pub(crate) const CHANGING: [(&str, &str, &str); 8] = [
    (
        "PUT",
        "/api/message",
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","texts":[{"when":"","text":"Doei"}]}"#,
    ),
    (
        "POST",
        "/api/message/move",
        r#"{"locale":"nl","path":"lang/nl.json","key":"Hello","to":"reviewed"}"#,
    ),
    (
        "POST",
        "/api/message/check",
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","texts":[{"when":"","text":"Doei"}]}"#,
    ),
    (
        "POST",
        "/api/bulk",
        r#"{"locale":"nl","action":"outdated","messages":[]}"#,
    ),
    (
        "POST",
        "/api/message/suggest",
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","engine":"tm-exact"}"#,
    ),
    (
        "POST",
        "/api/translate",
        r#"{"locale":"nl","messages":[{"path":"lang/nl.json","key":"Bye"}]}"#,
    ),
    (
        "POST",
        "/api/message/comments",
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","text":"Hm"}"#,
    ),
    (
        "POST",
        "/api/conflicts/settle",
        r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","choice":"-"}"#,
    ),
];

/// What was sent to each queue, as its name, the id and the JSON.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    pub(crate) sent: Mutex<Vec<(String, String, String)>>,
    pub(crate) refused: bool,
}

/// What `message` holds, as JSON whose members are in the order of their names.
fn data(message: &Outgoing) -> String {
    let event: serde_json::Value = serde_json::from_str(&message.envelope()).unwrap();
    event["data"].to_string()
}

/// The queue `name`, whose messages are events of the type `event`.
fn queue<T: Message>(name: &str, event: &str) -> Queue<T> {
    let envelope = Envelope::new("/reef/tests", event).unwrap();
    Queue::new(QueueName::new(name).unwrap(), envelope)
}

impl Sender for Sent {
    fn send(
        &self,
        queue: &QueueName,
        messages: Vec<Outgoing>,
    ) -> impl Future<Output = Result<(), SenderError>> + Send {
        let sent = if self.refused {
            Err(SenderError::unavailable("the queue is down"))
        } else {
            let mut sent = self.sent.lock().unwrap();
            for message in messages {
                let id = message.id().as_str().to_owned();
                sent.push((queue.as_str().to_owned(), id, data(&message)));
            }
            Ok(())
        };
        std::future::ready(sent)
    }
}

pub(crate) fn config(more: &str) -> Config {
    let text = format!(
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
         [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n{more}"
    );
    reef_config::read("reef.toml", &text).unwrap()
}

/// A project of `files`, each a path and its text.
pub(crate) fn files(of: &[(&str, &str)]) -> Arc<FakeFiles> {
    let files = FakeFiles::new();
    for (path, text) in of {
        let below = Below::new(path).unwrap();
        answered(files.write(&below, text.as_bytes().to_vec(), Kept::SHARED))
            .unwrap()
            .unwrap();
    }
    Arc::new(files)
}

pub(crate) fn text(files: &FakeFiles, path: &str) -> Option<String> {
    let bytes = answered(files.read(&Below::new(path).unwrap(), 1 << 20)).unwrap();
    bytes
        .unwrap()
        .map(|bytes| String::from_utf8(bytes).unwrap())
}

/// Files of this process, listed and written as those of the disk are.
struct Held(Arc<FakeFiles>);

impl Checkout for Held {
    fn paths(&self) -> impl Future<Output = Result<Vec<String>, Unlisted>> + Send {
        std::future::ready(Ok(self.0.paths()))
    }

    fn together(&self, _: &[String]) -> impl Future<Output = Instead> + Send {
        std::future::ready(Instead::new())
    }

    async fn commit(&self, written: &[Written], _: &By) -> Result<(), Uncommitted> {
        reef_engines::project::commit(&self.0, written).await
    }
}

/// The server over `files`, by `config`, sending to `sent`.
pub(crate) fn server(config: Config, files: &Arc<FakeFiles>, sent: &Arc<Sent>) -> Server {
    Server {
        config,
        files: Arc::clone(files) as _,
        checkout: Arc::new(Held(Arc::clone(files))),
        clock: Arc::new(FakeClock::at(NOW.parse().unwrap())),
        csrf: crate::loopback(PORT).unwrap(),
        pushes: queue("pushes", crate::hook::Pushed::EVENT),
        retranslations: queue("retranslations", crate::assist::Retranslate::EVENT),
        sender: Arc::clone(sent) as _,
        random: Arc::new(lunarlight_testkit::FakeRandom::seeded(7)),
        engines: std::collections::BTreeMap::new(),
        redactor: lunarlight_redact::Redactor::builder().build().unwrap(),
        spent: reef_engines::Spent::default(),
        cache: reef_engines::InMemory::default(),
        store: None,
        names: None,
        code: None,
        writing: crate::Writing::default(),
    }
}

/// `app` on the test host.
pub(crate) fn host(app: App<Server>) -> TestHost<Server> {
    answered(TestHost::start(app)).unwrap().unwrap()
}

/// What `host` answers a request of `method` to `uri` with `body` and
/// `headers`, as its status and its body. A request with a body is sent as
/// JSON from a page `reef edit` serves, and every one to where it listens,
/// but where `headers` says otherwise.
pub(crate) fn ask(
    host: &TestHost<Server>,
    method: Method,
    uri: &str,
    body: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, String) {
    let changing = method != Method::GET;
    let mut request = Request::builder().method(method).uri(uri);
    let named = |name: &str| {
        headers
            .iter()
            .any(|(said, _)| said.eq_ignore_ascii_case(name))
    };
    if !named("host") {
        request = request.header("host", HOST);
    }
    if changing && !named("origin") {
        request = request.header("origin", ORIGIN);
    }
    if !body.is_empty() {
        request = request.header("content-type", "application/json");
    }
    for (name, value) in headers {
        if !value.is_empty() {
            request = request.header(*name, *value);
        }
    }
    let request = request.body(body.as_bytes().to_vec()).unwrap();
    let response = answered(host.answer(request)).unwrap();
    let status = response.status();
    (status, String::from_utf8(response.into_body()).unwrap())
}

/// `body`, an edit of one message, naming the version the message is at now
/// as what it saw, as the editor does: `-` where there is no such message.
pub(crate) fn seen(host: &TestHost<Server>, body: &str) -> String {
    let mut edit: serde_json::Value = serde_json::from_str(body).unwrap();
    let named = |name: &str| edit[name].as_str().unwrap().replace(' ', "%20");
    let uri = format!(
        "/api/message?locale={}&path={}&key={}",
        named("locale"),
        named("path"),
        named("key")
    );
    let (_, shown) = ask(host, Method::GET, &uri, "", &[]);
    let shown: serde_json::Value = serde_json::from_str(&shown).unwrap();
    let version = shown["version"].as_str().unwrap_or("-");
    edit["seen"] = version.into();
    edit.to_string()
}

/// Has `files` refuse to write the file at `path`, and no other call.
pub(crate) fn unwritable(files: &FakeFiles, path: &str) {
    let path = Below::new(path).unwrap();
    let refused = FilesError::new(FilesErrorKind::Refused, &path, "read-only");
    files.fail_writes(&path, Fails::Always, refused);
}

/// Has someone write `text` at `path` once the file there was read next: as an
/// editor or git changes one while a save is made.
pub(crate) fn meddled(files: &FakeFiles, path: &str, text: &'static str) {
    let path = Below::new(path).unwrap();
    let at = path.clone();
    files.after_read(&path, move |files| {
        files.hold_file(&at, text.as_bytes(), Kept::SHARED).unwrap();
    });
}

/// A person holding `roles` in every language, admitted to every request.
#[derive(Debug, Clone)]
pub(crate) struct As(pub(crate) reef_workflow::Person);

impl lunarlight_moth::Before for As {
    fn before(
        &self,
        request: &mut http::request::Parts,
    ) -> impl Future<Output = Result<(), lunarlight_moth::Answered>> + Send {
        request.extensions.insert(self.0.clone());
        std::future::ready(Ok(()))
    }
}

pub(crate) fn person(id: &str, roles: &[&str]) -> reef_workflow::Person {
    reef_workflow::Person {
        id: id.to_owned(),
        roles: reef_workflow::Roles {
            everywhere: roles
                .iter()
                .map(|role| reef_model::Role::new(*role))
                .collect(),
            ..reef_workflow::Roles::default()
        },
    }
}

/// The problem document of the server's code `n`, answered with `status`.
pub(crate) fn problem(
    status: u16,
    n: u8,
    title: &str,
    detail: &str,
    means: &str,
    todo: &str,
) -> (StatusCode, String) {
    let detail = detail.replace('"', "\\\"");
    (
        StatusCode::from_u16(status).unwrap(),
        format!(
            r#"{{"type":"https://github.com/nightworksio/reef/blob/main/.docs/spec/server.md#reef-server-{n}","title":"{title}","status":{status},"detail":"{detail}","code":"REEF-SERVER-{n}","means":"{means}","todo":"{todo}","severity":"error"}}"#
        ),
    )
}

pub(crate) const UNDONE: &str = "Nothing was done.";
