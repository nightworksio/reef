//! What the tests of each tool share: a project, and a tool called as a
//! client calls it.

use std::collections::{BTreeMap, VecDeque};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use lunarlight_files::{Below, Files, Kept};
use lunarlight_mcp::{Session, Step};
use lunarlight_redact::{Keys, Redactor};
use lunarlight_secret::Secret;
use lunarlight_testkit::{FakeClock, FakeFiles};
use reef_engines::{Ask, DynEngine, Engine, EngineError, Kind, Proposal, Proposed, Said};
use serde_json::{Value, json};

use crate::{Engines, Reef};

pub(crate) const NOW: &str = "2026-12-27T10:00:00Z";

/// A secret the process holds.
pub(crate) const SECRET: &str = "sk-the-key-of-the-tests";

/// A project's `reef.toml`, in English and translated into Dutch and German.
pub(crate) const CONFIG: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\", \"de\"]\n\n\
    [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n\n\
    [[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{locale}/*.php\"\n\n\
    [[engine]]\nid = \"scripted\"\nkind = \"llm\"\nprovider = \"anthropic\"\nmodel = \"m\"\n\
    secret = \"A_KEY\"\n";

pub(crate) const ENGLISH: &str =
    "{\n    \"Save\": \"Save\",\n    \"Save the invoice\": \"Save the invoice\"\n}\n";

pub(crate) const PHP: &str = "<?php\n\nreturn [\n    'failed' => 'These credentials do not match :name.',\n    'wait' => 'Try again in :seconds seconds.',\n];\n";

/// What `future` comes to, polled until it does.
pub(crate) fn now<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    // Nothing in these tests waits for anything but to be polled again.
    loop {
        if let Poll::Ready(answer) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            return answer;
        }
    }
}

/// The project, with `more` files beside it or in place of its own.
pub(crate) fn files(more: &[(&str, &str)]) -> Arc<FakeFiles> {
    let files = Arc::new(FakeFiles::new());
    for (path, text) in [
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", "{\n    \"Save\": \"Opslaan\"\n}\n"),
        ("lang/en/auth.php", PHP),
        (
            "app/Login.php",
            "<?php\nfunction login() {\n    return __('auth.failed', ['name' => $name]);\n}\n",
        ),
    ]
    .iter()
    .chain(more)
    {
        put(&files, path, text);
    }
    files
}

pub(crate) fn put(files: &FakeFiles, path: &str, text: &str) {
    let path = Below::new(path).unwrap();
    now(files.write(&path, text.as_bytes().to_vec(), Kept::SHARED)).unwrap();
}

pub(crate) fn text(files: &FakeFiles, path: &str) -> Option<String> {
    let bytes = now(files.read(&Below::new(path).unwrap(), 1 << 20)).unwrap();
    bytes.map(|bytes| String::from_utf8(bytes).unwrap())
}

/// Every file of `files`, with its text.
pub(crate) fn all(files: &FakeFiles) -> BTreeMap<String, Option<String>> {
    let paths = files.paths().into_iter();
    paths
        .map(|path| (path.clone(), text(files, &path)))
        .collect()
}

/// What an engine of these tests spends each time it is asked.
pub(crate) const SPENT: u64 = 50_000;

/// An engine that answers what a test tells it to, and keeps what it was
/// sent.
#[derive(Default)]
pub(crate) struct Scripted {
    answers: Mutex<VecDeque<Result<&'static str, EngineError>>>,
    pub(crate) sent: Arc<Mutex<Vec<String>>>,
}

impl Scripted {
    pub(crate) fn of(answers: Vec<Result<&'static str, EngineError>>) -> Self {
        Self {
            answers: Mutex::new(answers.into()),
            sent: Arc::default(),
        }
    }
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
        let answers = asks.iter().filter_map(|ask| {
            let payload = serde_json::to_string(ask.payload).unwrap();
            self.sent.lock().unwrap().push(payload);
            let answer = self.answers.lock().unwrap().pop_front()?;
            Some(answer.map(|text| Proposal {
                engine: "scripted".to_owned(),
                texts: vec![Said::new("", text)],
                confidence: None,
                note: None,
            }))
        });
        std::future::ready(Proposed {
            answers: answers.collect(),
            spent: SPENT,
        })
    }
}

/// The project of `files`, by [`CONFIG`] and `more` of `reef.toml`,
/// translated by `engine`.
pub(crate) fn translating(more: &str, files: &Arc<FakeFiles>, engine: Scripted) -> Reef {
    by(&format!("{CONFIG}{more}"), files, engine)
}

/// The project of `files`, by the `reef.toml` that `text` is.
pub(crate) fn by(text: &str, files: &Arc<FakeFiles>, engine: Scripted) -> Reef {
    let config = reef_config::read("reef.toml", text).unwrap();
    let listed = Arc::clone(files);
    let known = || vec![Secret::new(SECRET.to_owned())];
    let withheld = Redactor::builder()
        .keys(Keys::none())
        .shapes(Vec::new())
        .known(known())
        .build();
    let redactor = Redactor::builder().known(known()).build().unwrap();
    let id = engine.id().to_owned();
    let engine: Box<dyn DynEngine + Send> = Box::new(engine);
    let engines = BTreeMap::from([(id, engine)]);
    Reef::new(
        config,
        (Arc::clone(files) as _, Arc::new(move || listed.paths())),
        Arc::new(FakeClock::at(NOW.parse().unwrap())),
        withheld.unwrap(),
        Engines::new(engines, redactor),
    )
}

pub(crate) fn reef(more: &str, files: &Arc<FakeFiles>) -> Reef {
    translating(more, files, Scripted::default())
}

/// What a tool answered: whether it refused, Reef's words, and the data.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Told {
    pub(crate) failed: bool,
    pub(crate) words: String,
    pub(crate) data: Value,
}

/// What a client is answered when it calls `tool` with `arguments`, in a
/// session of its own.
pub(crate) fn replied(reef: &Reef, tool: &str, arguments: &Value) -> Value {
    let server = reef.server().unwrap();
    let mut session = Session::new();
    let hello = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": { "name": "test", "version": "1" },
        },
    });
    session.receive(&server, &hello.to_string());
    let call = json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    });
    let steps = session.receive(&server, &call.to_string());
    let reply = if let [Step::Ask(asked)] = steps.as_slice() {
        let outcome = now(reef.answer(asked.ask()));
        let reply = session.answer(&server, asked.ticket(), &outcome);
        reply.unwrap().unwrap()
    } else {
        // A refusal of the session's own, before any tool is asked.
        let mut refused = String::new();
        for step in steps {
            if let Step::Reply(reply) = step {
                refused = reply;
            }
        }
        refused
    };
    serde_json::from_str(&reply).unwrap()
}

/// What `tool` answers `arguments`.
pub(crate) fn call(reef: &Reef, tool: &str, arguments: impl Into<Value>) -> Told {
    let reply = replied(reef, tool, &arguments.into());
    let result = &reply["result"];
    let content = result["content"].as_array();
    let content = content.unwrap();
    assert_eq!(content.len(), 2, "{reply}");
    Told {
        failed: result["isError"] == json!(true),
        words: content[0]["text"].as_str().unwrap().to_owned(),
        data: serde_json::from_str(content[1]["text"].as_str().unwrap()).unwrap(),
    }
}

/// The members of `list` named `name`.
pub(crate) fn each<'v>(list: &'v Value, name: &str) -> Vec<&'v Value> {
    let list = list.as_array().unwrap();
    list.iter().map(|item| &item[name]).collect()
}
