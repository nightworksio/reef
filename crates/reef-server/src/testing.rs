//! What the tests of each module share: a project, the server over it, and
//! a request answered.

use std::sync::{Arc, Mutex};

use http::{Method, Request, StatusCode};
use lunarlight_files::{Below, Files, FilesError, FilesErrorKind, Kept};
use lunarlight_moth::{App, TestHost};
use lunarlight_moth_queue::{Outgoing, Queue, QueueName, Sender, SenderError};
use lunarlight_testkit::{FakeClock, FakeFiles, answered};
use reef_config::Config;

use crate::Server;

/// The port `reef edit` listens on in these tests.
pub(crate) const PORT: u16 = 7341;

/// Where it is reached.
pub(crate) const HOST: &str = "127.0.0.1:7341";

/// A page it serves.
pub(crate) const ORIGIN: &str = "http://127.0.0.1:7341";

pub(crate) const NOW: &str = "2026-12-24T10:00:00Z";

pub(crate) const ENGLISH: &str = "{\n    \"Hello\": \"Hello\",\n    \"Paid on :date\": \"Paid on :date\",\n    \"Bye\": \"Bye\"\n}\n";
pub(crate) const DUTCH: &str = "{\n    \"Hello\": \"Hallo\"\n}\n";

/// What was sent to each queue, as its name, the id and the JSON.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    pub(crate) sent: Mutex<Vec<(String, String, String)>>,
    pub(crate) refused: bool,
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
                sent.push((queue.as_str().to_owned(), id, message.json().to_owned()));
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

/// The server over `files`, by `config`, sending to `sent`.
pub(crate) fn server(config: Config, files: &Arc<FakeFiles>, sent: &Arc<Sent>) -> Server {
    let listed = Arc::clone(files);
    Server {
        config,
        files: Arc::clone(files) as _,
        listing: Arc::new(move || listed.paths()),
        clock: Arc::new(FakeClock::at(NOW.parse().unwrap())),
        csrf: crate::loopback(PORT).unwrap(),
        pushes: Queue::new(QueueName::new("pushes").unwrap()),
        retranslations: Queue::new(QueueName::new("retranslations").unwrap()),
        sender: Arc::clone(sent) as _,
        random: Arc::new(lunarlight_testkit::FakeRandom::seeded(7)),
        engines: std::collections::BTreeMap::new(),
        redactor: lunarlight_redact::Redactor::builder().build().unwrap(),
        spent: reef_engines::Spent::default(),
        cache: reef_engines::InMemory::default(),
        notes: None,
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

/// Files that read as `files` do, and refuse to write the file at the path
/// it names, or any for an empty one.
pub(crate) struct Unwritable(pub(crate) Arc<FakeFiles>, pub(crate) &'static str);

impl Files for Unwritable {
    fn read(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        self.0.read(path, most)
    }

    fn write(
        &self,
        path: &Below,
        contents: Vec<u8>,
        kept: Kept,
    ) -> impl Future<Output = Result<(), FilesError>> + Send {
        let refused = self.1.is_empty() || path.as_str() == self.1;
        let refused = refused.then(|| FilesError::new(FilesErrorKind::Refused, path, "read-only"));
        let written = refused.map_or_else(
            || answered(self.0.write(path, contents, kept)).unwrap(),
            Err,
        );
        std::future::ready(written)
    }

    fn remove(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
        self.0.remove(path)
    }
}

/// Files that read as `files` do, but that someone changes the file at the
/// path it names in, once it was read: as an editor or git changes one while
/// a save is made.
pub(crate) struct Meddled(pub(crate) Arc<FakeFiles>, pub(crate) &'static str);

impl Files for Meddled {
    fn read(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        let read = answered(self.0.read(path, most)).unwrap();
        if path.as_str() == self.1 {
            let meddled = b"{\n    \"Hello\": \"Hoi\"\n}\n".to_vec();
            answered(self.0.write(path, meddled, Kept::SHARED))
                .unwrap()
                .unwrap();
        }
        std::future::ready(read)
    }

    fn write(
        &self,
        path: &Below,
        contents: Vec<u8>,
        kept: Kept,
    ) -> impl Future<Output = Result<(), FilesError>> + Send {
        self.0.write(path, contents, kept)
    }

    fn remove(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
        self.0.remove(path)
    }
}

/// A person holding `roles` in every language, admitted to every request.
#[derive(Debug, Clone)]
pub(crate) struct As(pub(crate) reef_workflow::Person);

impl lunarlight_moth::Admission for As {
    fn admit(&self, request: &mut http::request::Parts) -> impl Future<Output = ()> + Send {
        request.extensions.insert(self.0.clone());
        std::future::ready(())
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
