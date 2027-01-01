//! The tools as a client of HTTP calls them.

use std::convert::Infallible;

use http::Request;
use lunarlight_moth::{App, Incoming, TestHost, Wiring};
use lunarlight_moth_mcp::Mounted as _;
use lunarlight_testkit::FakeFiles;
use reef_workflow::Roles;
use serde_json::{Value, json};

use super::*;
use crate::testing::{Scripted, all, files, now, text, translating};

/// Who calls, as a header of the test says: the roles they hold everywhere or
/// in `nl`, and the tools their key opens.
struct Said(Caller);

impl<C> Extract<C> for Said {
    type Refused = Infallible;

    fn wiring() -> Wiring {
        Wiring::nothing()
    }

    fn extract(incoming: &Incoming, _: &Arc<C>) -> Result<Self, Infallible> {
        let header = |name: &str| {
            let value = incoming.headers().get(name);
            value.map_or("", |value| value.to_str().unwrap()).to_owned()
        };
        let role = Role::new(Role::TRANSLATOR);
        let roles = match header("x-role").as_str() {
            "everywhere" => Roles {
                everywhere: vec![role],
                ..Roles::default()
            },
            "nl" => Roles {
                locales: [("nl".parse().unwrap(), vec![role])].into(),
                ..Roles::default()
            },
            _ => Roles::default(),
        };
        let tools = header("x-tools");
        let tools = tools.split(',').filter_map(McpTool::named).collect();
        let person = Person {
            id: "ada".to_owned(),
            roles,
        };
        Ok(Self(Caller { person, tools }))
    }
}

impl From<Said> for Caller {
    fn from(said: Said) -> Self {
        said.0
    }
}

const ALL: &str = "search,show,check,add,translate";

struct Project {
    files: Arc<FakeFiles>,
    host: TestHost<()>,
}

fn project(more: &str, engine: Scripted) -> Project {
    let files = files(&[]);
    let reef = Arc::new(translating(more, &files, engine));
    let tools = served::<(), Said>(&reef, Listening::here(8080)).unwrap();
    let app = App::new(()).mcp::<Said>("/mcp", tools).unwrap();
    let host = now(TestHost::start(app)).unwrap();
    Project { files, host }
}

impl Project {
    /// What `method` is answered, whoever asks.
    fn post(&self, (role, tools): (&str, &str), method: &str, params: &Value) -> Value {
        let mut params = params.clone();
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let mut request = Request::post("/mcp")
            .header("host", "localhost:8080")
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", method)
            .header("x-role", role)
            .header("x-tools", tools);
        if let Some(name) = params["name"].as_str() {
            request = request.header("mcp-name", name);
        }
        let request = request.body(body.to_string().into_bytes()).unwrap();
        let answer = now(self.host.answer(request));
        assert_eq!(answer.status(), 200);
        serde_json::from_slice(answer.body()).unwrap()
    }

    /// Whether `tool` refused, and its data.
    fn call(&self, by: (&str, &str), tool: &str, arguments: &Value) -> (bool, Value) {
        let params = json!({ "name": tool, "arguments": arguments });
        let result = &self.post(by, "tools/call", &params)["result"];
        let data = result["content"][1]["text"].as_str().unwrap();
        (
            result["isError"] == json!(true),
            serde_json::from_str(data).unwrap(),
        )
    }
}

#[test]
fn the_tools_a_project_opens_are_listed_as_over_its_input() {
    let listed = |more: &str| {
        let answer = project(more, Scripted::default()).post(("", ""), "tools/list", &json!({}));
        let tools = answer["result"]["tools"].as_array().unwrap().clone();
        let name = |tool: &Value| tool["name"].as_str().unwrap().to_owned();
        let schema = tools
            .iter()
            .all(|tool| tool["inputSchema"]["type"] == json!("object"));
        assert!(schema);
        tools.iter().map(name).collect::<Vec<_>>()
    };
    assert_eq!(listed(""), ["search", "show", "check", "add"]);
    assert_eq!(
        listed("[mcp]\ntranslate = true\nadd = false\n"),
        ["search", "show", "check", "translate"]
    );
}

#[test]
fn whoever_holds_no_role_reads_and_changes_nothing() {
    let project = project("[mcp]\ntranslate = true\n", Scripted::default());
    let before = all(&project.files);
    let (failed, found) = project.call(("", ALL), "search", &json!({ "words": "save" }));
    assert!(!failed && found["found"] == json!(2), "{found}");
    for (tool, arguments) in [("show", json!({ "key": "Save" })), ("check", json!({}))] {
        assert!(!project.call(("", ALL), tool, &arguments).0, "{tool}");
    }
    for (tool, arguments) in [
        ("add", json!({ "key": "Close", "text": "Close" })),
        ("translate", json!({ "keys": ["Save the invoice"] })),
    ] {
        let (failed, data) = project.call(("", ALL), tool, &arguments);
        assert!(failed && data["refused"] == json!("role"), "{tool}: {data}");
    }
    assert_eq!(all(&project.files), before);
}

#[test]
fn a_key_opens_the_tools_it_was_made_for_alone() {
    let project = project("[mcp]\ntranslate = true\n", Scripted::default());
    let before = all(&project.files);
    for (tool, arguments) in [
        ("search", json!({ "words": "save" })),
        ("show", json!({ "key": "Save" })),
        ("check", json!({})),
        ("add", json!({ "key": "Close", "text": "Close" })),
        ("translate", json!({ "keys": ["Save"] })),
    ] {
        let others: Vec<&str> = ALL.split(',').filter(|one| *one != tool).collect();
        let (failed, data) = project.call(("everywhere", &others.join(",")), tool, &arguments);
        assert!(failed && data["refused"] == json!("key"), "{tool}: {data}");
    }
    assert_eq!(all(&project.files), before);
}

#[test]
fn a_translator_of_one_language_adds_a_text() {
    let project = project("", Scripted::default());
    let arguments = json!({ "key": "Close", "text": "Close" });
    let (failed, data) = project.call(("nl", ALL), "add", &arguments);
    assert!(!failed, "{data}");
    assert!(
        text(&project.files, "lang/en.json")
            .unwrap()
            .contains("\"Close\": \"Close\"")
    );
}

#[test]
fn a_translator_has_their_own_languages_translated_and_no_other() {
    let engine = Scripted::of(vec![Ok("Sla de factuur op")]);
    let sent = Arc::clone(&engine.sent);
    let project = project("[mcp]\ntranslate = true\n", engine);
    let key = "Save the invoice";
    for locales in [json!(["de"]), json!(["nl", "de"])] {
        let arguments = json!({ "keys": [key], "locales": locales });
        let (failed, data) = project.call(("nl", ALL), "translate", &arguments);
        assert!(failed, "{data}");
        assert_eq!(
            (&data["refused"], &data["languages"]),
            (&json!("role"), &json!(["de"]))
        );
    }
    assert!(sent.lock().unwrap().is_empty());
    // Where none is named, it is theirs.
    let (failed, data) = project.call(("nl", ALL), "translate", &json!({ "keys": [key] }));
    assert!(!failed && data["written"] == json!(1), "{data}");
    assert_eq!(sent.lock().unwrap().len(), 1);
    assert!(
        text(&project.files, "lang/nl.json")
            .unwrap()
            .contains("Sla de factuur op")
    );
    assert_eq!(text(&project.files, "lang/de.json"), None);
}
