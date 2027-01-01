//! What the tests share: a repository on a Forgejo of its own, as much of its
//! API as a branch's files ask for, answered in this process.
//!
//! Forgejo writes several files as one commit in one request, so the least of
//! the three forges stands for them here. GitHub's API is stood in for where
//! the module runs in the Worker's runtime (`.github/scripts/worker.mjs`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use lunarlight_encoding::{decode_base64, encode_base64};
use lunarlight_http::{Http, HttpError, Method, Request, Response, percent};
use lunarlight_testkit::exchange::{header, response};
use serde_json::{Value, json};

use reef_auth::Log;

/// The API of the repository.
const REPOSITORY: &str = "https://git.example/api/v1/repos/acme/app";

/// Where the `OpenID` provider is.
pub(crate) const ISSUER: &str = "https://id.example";

pub(crate) const TOKEN: &str = "token-of-the-forge-of-the-tests";

/// What a commit left: each file by its path.
type Files = BTreeMap<String, Vec<u8>>;

#[derive(Default)]
struct State {
    /// Each commit of the branch, the first one first, with its message.
    commits: Vec<(String, Files)>,
    /// Whom the last commit written through the API names as its author.
    author: Option<Value>,
    /// What the `OpenID` provider says of itself, where there is one.
    says: Option<Value>,
    /// What another writer commits as the next write is asked for.
    racing: Option<(String, Vec<u8>)>,
    /// Whether the forge answers that it is down, or takes no commit.
    down: bool,
    closed: bool,
    asked: Vec<String>,
    /// Whose the token is, where the forge says.
    login: Option<String>,
    /// What it was asked to make beside a commit, which it refuses.
    made: Vec<(String, Value)>,
    /// The repository's default branch, where it has one, and how many commits
    /// the branch has that it has not: no such branch where none is said.
    default: Option<String>,
    ahead: Option<u64>,
    /// Its pull requests, which it opens where it may.
    pulls: Vec<Value>,
    opens: bool,
}

/// A repository whose branch `translations` the Worker reads and writes.
#[derive(Clone, Default)]
pub(crate) struct Hub(Arc<Mutex<State>>);

/// The id of the commit `at`, counted from the first.
fn id(at: usize) -> String {
    format!("{at:040x}")
}

/// What names a file that holds `content`.
fn blob(content: &[u8]) -> String {
    let sum = content.iter().fold(7_u64, |sum, byte| {
        sum.wrapping_mul(31).wrapping_add(u64::from(*byte))
    });
    format!("{sum:040x}")
}

fn said(status: u16, body: &Value) -> Response {
    response(status, &[], body.to_string())
}

/// The pull request `number` of the branch at `sha` into `base`, as the forge
/// describes it: `open`, `closed` or `merged`.
fn pull(number: usize, base: &str, sha: &str, stands: &str) -> Value {
    let at = "2026-12-01T00:00:00Z";
    json!({
        "number": number, "title": "Translate", "body": "",
        "html_url": format!("https://git.example/acme/app/pulls/{number}"),
        "state": if stands == "open" { "open" } else { "closed" },
        "merged": stands == "merged", "created_at": at,
        "base": { "ref": base },
        "head": { "ref": "translations", "sha": sha },
    })
}

fn missing() -> Response {
    said(404, &json!({ "message": "there is none" }))
}

impl State {
    fn commit(&mut self, message: &str, changes: Vec<(String, Vec<u8>)>) {
        let mut files = self
            .commits
            .last()
            .map_or_else(Files::new, |last| last.1.clone());
        files.extend(changes);
        self.commits.push((message.to_owned(), files));
    }

    /// The files of the commit `reference` names.
    fn at(&self, reference: &str) -> &Files {
        // A commit, or the branch by its name.
        let last = self.commits.len() - 1;
        let at = usize::from_str_radix(reference, 16).unwrap_or(last);
        &self.commits[at].1
    }

    /// What `tree`, a commit and a directory of it, holds: all below it where
    /// it is `deep`.
    fn tree(&self, tree: &str, deep: bool) -> Response {
        let (reference, directory) = tree.split_once(':').unwrap_or((tree, ""));
        let mut entries = BTreeMap::new();
        for (path, content) in self.at(reference) {
            let rest = match directory {
                "" => Some(path.as_str()),
                _ => path.strip_prefix(&format!("{directory}/")),
            };
            let Some(rest) = rest else {
                continue;
            };
            let parts: Vec<&str> = rest.split('/').collect();
            for depth in 1..parts.len() {
                if deep || depth == 1 {
                    let at = parts[..depth].join("/");
                    let sha = blob(at.as_bytes());
                    let entry = json!({ "path": at, "mode": "040000", "type": "tree", "sha": sha });
                    entries.insert(at, entry);
                }
            }
            if deep || parts.len() == 1 {
                let entry = json!({
                    "path": rest, "mode": "100644", "type": "blob",
                    "sha": blob(content), "size": content.len(),
                });
                entries.insert(rest.to_owned(), entry);
            }
        }
        if entries.is_empty() {
            return said(400, &json!({ "message": "it finds no tree" }));
        }
        let entries: Vec<Value> = entries.into_values().collect();
        said(200, &json!({ "sha": "t", "tree": entries }))
    }

    /// Several files written as one commit, each only where it is what the
    /// request says it is.
    fn write(&mut self, body: &Value) -> Response {
        if let Some((path, content)) = self.racing.take() {
            self.commit("Another's", vec![(path, content)]);
        }
        let held = &self.commits.last().unwrap().1;
        let (mut changes, mut gone) = (Vec::new(), Vec::new());
        for file in body["files"].as_array().unwrap() {
            let path = file["path"].as_str().unwrap();
            let sha = file.get("sha").and_then(Value::as_str);
            if held.get(path).map(|held| blob(held)).as_deref() != sha {
                return said(
                    422,
                    &json!({ "message": "it is not what the write expects" }),
                );
            }
            if file["operation"] == "delete" {
                gone.push(path.to_owned());
                continue;
            }
            let content = decode_base64(file["content"].as_str().unwrap()).unwrap();
            changes.push((path.to_owned(), content));
        }
        self.author = body.get("author").cloned();
        self.commit(body["message"].as_str().unwrap(), changes);
        let last = &mut self.commits.last_mut().unwrap().1;
        last.retain(|path, _| !gone.contains(path));
        let sha = id(self.commits.len() - 1);
        said(201, &json!({ "files": [], "commit": { "sha": sha } }))
    }
}

impl Hub {
    /// One whose branch holds `files`.
    pub(crate) fn holding(files: &[(&str, &str)]) -> Self {
        let hub = Self::default();
        let files = files.iter();
        let files = files.map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec()));
        hub.state().commit("The first", files.collect());
        hub
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    /// The message of each commit, the first one first.
    pub(crate) fn messages(&self) -> Vec<String> {
        let state = self.state();
        state
            .commits
            .iter()
            .map(|commit| commit.0.clone())
            .collect()
    }

    /// Whom the last commit names as its author, where it names anybody.
    pub(crate) fn author(&self) -> Option<Value> {
        self.state().author.clone()
    }

    /// What the file at `path` holds now.
    pub(crate) fn text(&self, path: &str) -> Option<String> {
        let state = self.state();
        let held = state.commits.last()?.1.get(path)?;
        Some(String::from_utf8(held.clone()).unwrap())
    }

    /// Has another write `text` at `path`, once the next write is asked for.
    pub(crate) fn racing(&self, path: &str, text: &str) {
        self.state().racing = Some((path.to_owned(), text.as_bytes().to_vec()));
    }

    /// Has the forge answer that it is down from here on.
    pub(crate) fn falls(&self) {
        self.state().down = true;
    }

    /// Has the forge take no commit from here on.
    pub(crate) fn closes(&self) {
        self.state().closed = true;
    }

    /// Has the `OpenID` provider at [`ISSUER`] say `says` of itself.
    pub(crate) fn issues(&self, says: Value) {
        self.state().says = Some(says);
    }

    /// Has another write `text` at `path`, or take it away for none.
    pub(crate) fn pushes(&self, path: &str, text: Option<&str>) {
        let mut state = self.state();
        let content = text.unwrap_or_default().as_bytes().to_vec();
        state.commit("A push", vec![(path.to_owned(), content)]);
        if text.is_none() {
            state.commits.last_mut().unwrap().1.remove(path);
        }
    }

    /// Has the forge say that the token is `login`'s.
    pub(crate) fn knows(&self, login: &str) {
        self.state().login = Some(login.to_owned());
    }

    /// Has the repository have the default branch `default`, which the branch is
    /// `ahead` commits of.
    pub(crate) fn bases(&self, default: Option<&str>, ahead: Option<u64>) {
        let mut state = self.state();
        state.default = default.map(str::to_owned);
        state.ahead = ahead;
    }

    /// Has the forge open pull requests.
    pub(crate) fn opens(&self) {
        self.state().opens = true;
    }

    /// Has the last pull request stand as `stands`.
    pub(crate) fn stands(&self, stands: &str) {
        let mut state = self.state();
        let last = state.pulls.pop().unwrap();
        let text = |at: &Value| at.as_str().unwrap().to_owned();
        let (base, sha) = (text(&last["base"]["ref"]), text(&last["head"]["sha"]));
        let number = state.pulls.len() + 1;
        state.pulls.push(pull(number, &base, &sha, stands));
    }

    /// What it was asked to make beside a commit.
    pub(crate) fn made(&self) -> Vec<(String, Value)> {
        self.state().made.clone()
    }

    /// Has the forge answer again, and take commits.
    pub(crate) fn rises(&self) {
        let mut state = self.state();
        (state.down, state.closed) = (false, false);
    }

    /// The requests it was asked since it was asked `before` of them.
    pub(crate) fn since(&self, before: usize) -> Vec<String> {
        self.state().asked.split_off(before)
    }

    /// How many requests it was asked.
    pub(crate) fn asked(&self) -> usize {
        self.state().asked.len()
    }

    fn answer(&self, request: &Request) -> Response {
        let mut state = self.state();
        let url = request.url.expose().to_string();
        // A name the egress lets through, where it is asked through one.
        let url = url.replace("https://git.acme.dev/", "https://git.example/");
        state.asked.push(url.clone());
        if url == format!("{ISSUER}/.well-known/openid-configuration") {
            // Nobody's token goes to who signs people in.
            assert_eq!(header(request, "authorization"), None);
            return match &state.says {
                Some(says) => said(200, says),
                None => missing(),
            };
        }
        if state.down || (state.closed && request.method != Method::Get) {
            return said(503, &json!({ "message": "the forge is down" }));
        }
        assert_eq!(
            header(request, "authorization"),
            Some(format!("token {TOKEN}")),
            "{url}"
        );
        if url == "https://git.example/api/v1/user" {
            return match &state.login {
                Some(login) => said(200, &json!({ "id": 1, "login": login })),
                None => said(403, &json!({ "message": "the token may not read it" })),
            };
        }
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let path = path.strip_prefix(REPOSITORY).unwrap();
        let path = String::from_utf8(percent::decode(path)).unwrap();
        if request.method == Method::Post {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            if path == "/pulls" && state.opens {
                let sha = id(state.commits.len() - 1);
                let base = body["base"].as_str().unwrap().to_owned();
                let pull = pull(state.pulls.len() + 1, &base, &sha, "open");
                state.made.push((path, body));
                state.pulls.push(pull.clone());
                return said(201, &pull);
            }
            if path != "/contents" {
                state.made.push((path, body));
                return said(403, &json!({ "message": "nobody makes one here" }));
            }
            return state.write(&body);
        }
        if path.is_empty() {
            let of = json!({
                "id": 1, "name": "app", "full_name": "acme/app",
                "html_url": "https://git.example/acme/app", "default_branch": state.default,
            });
            return said(200, &of);
        }
        if path.starts_with("/compare/") {
            let compared = |ahead: u64| said(200, &json!({ "total_commits": ahead }));
            return state.ahead.map_or_else(missing, compared);
        }
        if path == "/pulls" {
            return said(200, &json!(state.pulls));
        }
        if let Some(name) = path.strip_prefix("/branches/") {
            if name != "translations" || state.commits.is_empty() {
                return missing();
            }
            let commit = json!({ "id": id(state.commits.len() - 1) });
            return said(
                200,
                &json!({ "name": name, "commit": commit, "protected": false }),
            );
        }
        if let Some(tree) = path.strip_prefix("/git/trees/") {
            // It lists a tree on one page, and counts it, so no other is asked for.
            return state.tree(tree, query.contains("recursive"));
        }
        let file = path.strip_prefix("/contents/").unwrap();
        if request.method == Method::Put {
            // One file of its own is the same write, in another form.
            let mut body: Value = serde_json::from_slice(&request.body).unwrap();
            let mut one = json!({ "path": file, "content": body["content"] });
            if let Some(sha) = body.get("sha") {
                one["sha"] = sha.clone();
            }
            body["files"] = json!([one]);
            return state.write(&body);
        }
        let reference = query
            .split('&')
            .find_map(|field| field.strip_prefix("ref="));
        let content = &state.at(reference.unwrap())[file];
        let body = json!({
            "type": "file", "encoding": "base64", "path": file, "size": content.len(),
            "content": encode_base64(content), "sha": blob(content),
        });
        said(200, &body)
    }
}

impl Http for Hub {
    fn send(&self, request: Request) -> impl Future<Output = Result<Response, HttpError>> + Send {
        std::future::ready(Ok(self.answer(&request)))
    }
}

/// What was said to a log.
#[derive(Clone, Default)]
pub(crate) struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    pub(crate) fn log(&self) -> Log {
        let heard = Arc::clone(&self.0);
        Arc::new(move |what| heard.lock().unwrap().push(what.to_owned()))
    }

    pub(crate) fn said(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}
