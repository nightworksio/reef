use std::fs;
use std::path::PathBuf;

use lunarlight_http::{Headers, Method, Response};
use lunarlight_testkit::ScriptedHttp;
use reef_model::{Fingerprint, Key, Locale, Message, State, Syntax};
use reef_store::{Edit, Held};
use reef_workflow::{Change, Sheet, Standing};

use super::*;

const PROJECT: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"store\"\n\
                       layer = \"container\"\n\n[[catalog]]\nformat = \"laravel-json\"\n\
                       path = \"lang/{locale}.json\"\n\n[publish]\nbase = \"main\"\n";
const API: &str = "https://api.github.com/repos/acme/app";
const TOKEN: &str = "ghs_0123456789abcdefghijklmnopqrstuvwxyz";
const NL: &str = "lang/nl.json";

/// A project in an empty directory of one test, and the environment that
/// names its store and its repository.
fn project(test: &str, toml: &str) -> (PathBuf, Environment) {
    let root = std::env::temp_dir().join(format!("reef-publish-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("lang")).unwrap();
    fs::write(root.join("reef.toml"), toml).unwrap();
    fs::write(root.join("lang/en.json"), "{\n    \"a\": \"A\"\n}\n").unwrap();
    let address = format!("sqlite:{}", root.join("reef.db").display());
    let vars = [
        ("DATABASE_URL", address.as_str()),
        ("GITHUB_REPOSITORY", "acme/app"),
        ("GITHUB_TOKEN", TOKEN),
        ("GITHUB_ACTIONS", "true"),
    ];
    let vars = vars.map(|(name, value)| (name.to_owned(), value.to_owned()));
    let environment = Environment {
        vars: vars.into_iter().collect(),
    };
    (root, environment)
}

/// Has the store hold `text` as the Dutch of `a`.
fn store(environment: &Environment, text: &str) {
    let config = reef_config::read("reef.toml", PROJECT).unwrap();
    let stored = server::blocking(async {
        let (kv, space) = database::opened(&config, environment).await?;
        let sheet = Sheet {
            path: NL.to_owned(),
            locale: "nl".parse::<Locale>().unwrap(),
        };
        let edit = Edit {
            key: Key::new("a"),
            was: None,
            now: Some(Held {
                message: Message::new(Syntax::Plain, text),
                description: None,
            }),
        };
        let sheets = Sheets::new(&kv, space);
        sheets.write(&sheet, &[edit]).await.map_err(refused)
    });
    stored.unwrap();
}

fn run(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
    http: &ScriptedHttp,
) -> Result<String, String> {
    let done = server::blocking(ran(root, arguments, environment, http));
    http.finish().unwrap();
    done.map_err(|stopped| stopped.to_string())
}

fn answer(status: u16, body: &str) -> Response {
    Response::new(status, Headers::new(), body.to_owned())
}

/// The forge, which holds `held` of the Dutch file on `branch`: base64, or
/// nothing.
fn holds(http: ScriptedHttp, branch: &str, held: Option<(&str, usize)>) -> ScriptedHttp {
    let url = format!("{API}/contents/{NL}?ref={}", branch.replace('/', "%2F"));
    let body = held.map(|(base64, size)| {
        format!(
            r#"{{"type":"file","sha":"r1","size":{size},"content":"{base64}","encoding":"base64"}}"#
        )
    });
    let answered = match body {
        Some(body) => answer(200, &body),
        None => answer(404, ""),
    };
    http.answering(Method::Get, url, answered)
}

/// `{"a": "Aap"}`, as the forge writes the bytes of a file.
const AAP: (&str, usize) = ("eyJhIjogIkFhcCJ9", 12);

#[test]
fn what_the_store_holds_is_committed_onto_the_base() {
    let commit = PROJECT.replace("base = ", "into = \"commit\"\nbase = ");
    let (root, mut environment) = project("commit", &commit);
    // Nothing in the store is no reason to empty a file.
    let http = ScriptedHttp::default();
    let nothing = run(&root, &[], &environment, &http).unwrap_err();
    assert!(
        nothing.starts_with("the store holds no message of"),
        "{nothing}"
    );

    store(&environment, "Aap");
    // A commit is nobody's to find again, so no account is asked for.
    environment.vars.remove("GITHUB_ACTIONS");
    let http = holds(ScriptedHttp::default(), "main", None).answering(
        Method::Put,
        format!("{API}/contents/{NL}"),
        answer(201, r#"{"content":{"sha":"r2"},"commit":{"sha":"c1"}}"#),
    );
    let done = run(&root, &["--config", "reef.toml"], &environment, &http);
    assert_eq!(done.unwrap(), "Committed to `main`: c1.");
    let sent = http.sent().pop().unwrap();
    let body: serde_json::Value = serde_json::from_slice(&sent.body).unwrap();
    // What a new file starts as, with the message in it.
    assert_eq!(body["content"], "ewogICJhIjogIkFhcCIKfQo=");

    // The file there says it already, laid out its own way.
    let http = holds(ScriptedHttp::default(), "main", Some(AAP));
    let done = run(&root, &[], &environment, &http).unwrap();
    assert_eq!(
        done,
        "The repository says what the store holds; nothing was committed."
    );
    let http = holds(ScriptedHttp::default(), "main", Some(("/w==", 1)));
    let binary = run(&root, &[], &environment, &http).unwrap_err();
    assert!(binary.contains("it is not UTF-8 text"), "{binary}");
    let http = holds(ScriptedHttp::default(), "main", Some(("ew==", 1)));
    let broken = run(&root, &[], &environment, &http).unwrap_err();
    assert!(broken.contains("line 1"), "{broken}");

    // A forge that quotes the token it was sent is not quoted.
    let http = holds(ScriptedHttp::default(), "main", None).answering(
        Method::Put,
        format!("{API}/contents/{NL}"),
        answer(403, &format!(r#"{{"message":"{TOKEN} may not"}}"#)),
    );
    let refused = run(&root, &[], &environment, &http).unwrap_err();
    assert!(
        refused.starts_with("not everything was published"),
        "{refused}"
    );
    assert!(!refused.contains(TOKEN), "{refused}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_pull_request_is_said_with_what_it_holds() {
    let (root, environment) = project("pull", PROJECT);
    store(&environment, "Aap");
    let head = "reef/translations";
    let there = format!(
        r#"{{"name":"{head}","commit":{{"sha":"h1","commit":{{"tree":{{"sha":"t1"}}}}}}}}"#
    );
    let pull = r#"{"number":7,"title":"Update the translations","body":"x","html_url":"https://github.com/acme/app/pull/7","state":"open","created_at":"2026-12-22T10:00:00Z","user":{"login":"github-actions[bot]"},"head":{"ref":"reef/translations","sha":"h1"},"base":{"ref":"main"}}"#;
    let http = holds(ScriptedHttp::default(), "main", None).answering(
        Method::Get,
        format!("{API}/branches/reef%2Ftranslations"),
        answer(200, &there),
    );
    let http = holds(http, head, Some(AAP))
        .answering(
            Method::Get,
            format!("{API}/pulls?state=open&head=acme:reef%2Ftranslations&sort=updated&direction=desc&per_page=100"),
            answer(200, "[]"),
        )
        .answering(Method::Post, format!("{API}/pulls"), answer(201, pull));
    let done = run(&root, &[], &environment, &http).unwrap();
    assert_eq!(
        done,
        "Committed to `reef/translations`: nothing new. The pull request is opened: \
         https://github.com/acme/app/pull/7"
    );
    let kept = said(&Published::Pulled {
        branch: head.to_owned(),
        commits: vec!["c1".to_owned(), "c2".to_owned()],
        url: "https://github.com/acme/app/pull/7".to_owned(),
        opened: false,
    });
    assert!(
        kept.starts_with("Committed to `reef/translations`: c1, c2. The pull request is kept: ")
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn what_it_cannot_publish_is_refused_before_the_forge_is_asked() {
    let refusal = |test: &str, toml: &str, arguments: &[&str], without: &str| {
        let (root, mut environment) = project(test, toml);
        environment.vars.remove(without);
        let http = ScriptedHttp::default();
        let refused = run(&root, arguments, &environment, &http).unwrap_err();
        fs::remove_dir_all(&root).unwrap();
        refused
    };
    let usage = refusal("usage", PROJECT, &["--into"], "");
    assert_eq!(
        usage,
        format!("`--into` is not an option of it\nusage: {USAGE}")
    );
    let files = refusal("files", &PROJECT.replace("\"store\"", "\"files\""), &[], "");
    assert!(files.starts_with("in `files` truth"), "{files}");
    let hybrid = refusal(
        "hybrid",
        &PROJECT.replace("\"store\"", "\"hybrid\""),
        &[],
        "",
    );
    assert!(hybrid.contains("`reef sync` writes"), "{hybrid}");
    let account = refusal("account", PROJECT, &[], "GITHUB_ACTIONS");
    assert!(account.contains("with `--account`"), "{account}");
    let unnamed = refusal("unnamed", PROJECT, &["--account=reef"], "GITHUB_REPOSITORY");
    assert!(
        unnamed.starts_with("GITHUB_REPOSITORY is not set"),
        "{unnamed}"
    );
    let token = refusal("token", PROJECT, &[], "GITHUB_TOKEN");
    assert!(token.starts_with("GITHUB_TOKEN: "), "{token}");
}

#[test]
fn the_command_reaches_no_forge_without_a_project() {
    let root = std::env::temp_dir().join(format!("reef-publish-none-{}", std::process::id()));
    let stopped = publish(&root, &[], &Environment::default()).unwrap_err();
    assert!(stopped.to_string().starts_with("reef.toml cannot be read"));
}

#[test]
fn where_a_translation_stands_is_published_with_it() {
    // `msgid "a"` with `msgstr "Aap"`, and the same after a `#, fuzzy`.
    const FINISHED: &str =
        "bXNnaWQgIiIKbXNnc3RyICIiCiJMYW5ndWFnZTogbmxcbiIKCm1zZ2lkICJhIgptc2dzdHIgIkFhcCIK";
    const FUZZY: &str = "bXNnaWQgIiIKbXNnc3RyICIiCiJMYW5ndWFnZTogbmxcbiIKCiMsIGZ1enp5Cm1zZ2lkICJhIgptc2dzdHIgIkFhcCIK";
    let toml = PROJECT
        .replace("laravel-json", "po")
        .replace("lang/{locale}.json", "po/{locale}.po")
        .replace("base = ", "into = \"commit\"\nbase = ");
    let (root, environment) = project("stands", &toml);
    fs::create_dir_all(root.join("po")).unwrap();
    let english = "msgid \"\"\nmsgstr \"\"\n\nmsgid \"a\"\nmsgstr \"\"\n";
    fs::write(root.join("po/en.po"), english).unwrap();
    let config = reef_config::read("reef.toml", &toml).unwrap();
    let stored = server::blocking(async {
        let (kv, space) = database::opened(&config, &environment).await?;
        let sheet = Sheet {
            path: "po/nl.po".to_owned(),
            locale: "nl".parse::<Locale>().unwrap(),
        };
        let (key, message) = (Key::new("a"), Message::new(Syntax::Plain, "Aap"));
        let text = Some(Fingerprint::of_message(&message));
        let stands = Standing {
            state: State::new("machine"),
            text,
            ..Standing::missing()
        };
        let change = Change {
            key: key.clone(),
            was: Vec::new(),
            now: Some(stands),
        };
        let edit = Edit {
            key,
            was: None,
            now: Some(Held {
                message,
                description: None,
            }),
        };
        let sheets = Sheets::new(&kv, space.clone());
        sheets.write(&sheet, &[edit]).await.map_err(refused)?;
        let ledger = StoreLedger::new(&kv, space);
        ledger.write(&sheet, &[change]).await.map_err(refused)
    });
    stored.unwrap();
    let held = format!(
        r#"{{"type":"file","sha":"r1","size":60,"content":"{FINISHED}","encoding":"base64"}}"#
    );
    let url = format!("{API}/contents/po/nl.po");
    let http = ScriptedHttp::default()
        .answering(Method::Get, format!("{url}?ref=main"), answer(200, &held))
        .answering(
            Method::Put,
            url,
            answer(200, r#"{"content":{"sha":"r2"},"commit":{"sha":"c1"}}"#),
        );
    let done = run(&root, &[], &environment, &http);
    assert_eq!(done.unwrap(), "Committed to `main`: c1.");
    let sent = http.sent().pop().unwrap();
    let body: serde_json::Value = serde_json::from_slice(&sent.body).unwrap();
    assert_eq!(body["content"], FUZZY);
    let _ = fs::remove_dir_all(root);
}
