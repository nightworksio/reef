//! What the tests of each module share: a project, the server over it, and
//! a request answered.

use std::sync::{Arc, Mutex};

use http::{Method, Request, StatusCode};
use lunarlight_files::{Below, Entry, Files, FilesError, FilesErrorKind, Kept, Place};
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

/// Every call of the files port but a read, a write and a removal, as the
/// files in the field `$inner` answer it.
macro_rules! other_calls_of {
    ($inner:tt) => {
        fn create(
            &self,
            path: &Below,
            contents: Vec<u8>,
            kept: Kept,
        ) -> impl Future<Output = Result<bool, FilesError>> + Send {
            self.$inner.create(path, contents, kept)
        }

        fn rename(
            &self,
            from: &Below,
            to: &Below,
            kept: Kept,
        ) -> impl Future<Output = Result<bool, FilesError>> + Send {
            self.$inner.rename(from, to, kept)
        }

        fn exists(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
            self.$inner.exists(path)
        }

        fn make_directory(
            &self,
            path: &Below,
            kept: Kept,
        ) -> impl Future<Output = Result<bool, FilesError>> + Send {
            self.$inner.make_directory(path, kept)
        }

        fn list(
            &self,
            directory: Place<'_>,
            most: usize,
        ) -> impl Future<Output = Result<Option<Vec<Entry>>, FilesError>> + Send {
            self.$inner.list(directory, most)
        }

        fn modified(
            &self,
            path: &Below,
        ) -> impl Future<Output = Result<Option<std::time::SystemTime>, FilesError>> + Send {
            self.$inner.modified(path)
        }

        fn walk(
            &self,
            directory: Place<'_>,
            walk: lunarlight_files::Walk,
            after: &lunarlight_files::Cursor,
        ) -> impl Future<Output = Result<Option<lunarlight_files::Walked>, FilesError>> + Send {
            self.$inner.walk(directory, walk, after)
        }
    };
}

pub(crate) use other_calls_of;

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

    other_calls_of!(0);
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

    other_calls_of!(0);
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

#[test]
fn a_double_answers_every_other_call_as_its_files_do() {
    let double = Unwritable(files(&[("lang/en.json", ENGLISH)]), "");
    let below = |path: &str| Below::new(path).unwrap();
    let (en, nl, lang) = (below("lang/en.json"), below("lang/nl.json"), below("lang"));
    let shared = Kept::SHARED;
    let create = answered(double.create(&nl, Vec::new(), shared));
    assert_eq!(create.unwrap(), Ok(true));
    assert_eq!(answered(double.remove(&nl)).unwrap(), Ok(true));
    assert_eq!(answered(double.rename(&en, &nl, shared)).unwrap(), Ok(true));
    assert_eq!(answered(double.exists(&en)).unwrap(), Ok(false));
    let made = answered(double.make_directory(&lang, shared));
    assert_eq!(made.unwrap(), Ok(false));
    let listed = answered(double.list(Place::from(&lang), 9)).unwrap();
    assert_eq!(listed.unwrap().unwrap().len(), 1);
    let start = lunarlight_files::Cursor::start();
    let walked = answered(double.walk(Place::from(&lang), lunarlight_files::Walk::deep(), &start));
    assert_eq!(walked.unwrap().unwrap().unwrap().found().len(), 1);
    let modified = answered(double.modified(&nl)).unwrap();
    assert!(modified.unwrap().is_some());
}
