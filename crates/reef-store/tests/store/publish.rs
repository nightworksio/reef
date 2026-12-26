//! `reef publish`, against what GitLab answers.

use lunarlight_forge::{Api, Forge, Repository};
use lunarlight_http::{Headers, Method, Response};
use lunarlight_testkit::{ScriptedHttp, answered};
use reef_config::{Onto, Publish};
use reef_store::{PublishError, Published};

const API: &str = "https://gitlab.com/api/v4/projects/acme%2Fapp";
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn repository() -> Repository {
    let api = Api::at(Forge::GitLab, "https://gitlab.com/api/v4").unwrap();
    api.repository("acme/app").unwrap()
}

fn settings(into: Onto, base: Option<&str>) -> Publish {
    Publish {
        into,
        base: base.map(str::to_owned),
        ..Publish::default()
    }
}

fn answer(status: u16, body: &str) -> Response {
    Response::new(status, Headers::new(), body.to_owned())
}

/// What GitLab answers for the file at `path` on `branch`: `base64` its
/// content, at the revision `revision`, or none.
fn file(http: ScriptedHttp, branch: &str, path: &str, held: Option<(&str, &str)>) -> ScriptedHttp {
    let url = format!(
        "{API}/repository/files/{}?ref={}",
        path.replace('/', "%2F"),
        branch.replace('/', "%2F")
    );
    let answered = match held {
        Some((base64, revision)) => {
            let size = base64.len() / 4 * 3 - base64.matches('=').count();
            let body = format!(
                r#"{{"file_name": "x", "file_path": "{path}", "size": {size}, "encoding": "base64", "content": "{base64}", "ref": "{branch}", "blob_id": "b{revision}", "commit_id": "c9", "last_commit_id": "{revision}"}}"#
            );
            answer(200, &body)
        }
        None => answer(404, r#"{"message": "404 File Not Found"}"#),
    };
    http.answering(Method::Get, url, answered)
}

fn branch(http: ScriptedHttp, name: &str, there: bool) -> ScriptedHttp {
    let url = format!("{API}/repository/branches/{}", name.replace('/', "%2F"));
    let answered = if there {
        answer(
            200,
            &format!(r#"{{"name": "{name}", "commit": {{"id": "{SHA}"}}, "protected": false}}"#),
        )
    } else {
        answer(404, r#"{"message": "404 Branch Not Found"}"#)
    };
    http.answering(Method::Get, url, answered)
}

fn committed(http: ScriptedHttp, id: &str) -> ScriptedHttp {
    let url = format!("{API}/repository/commits");
    http.answering(
        Method::Post,
        url,
        answer(201, &format!(r#"{{"id": "{id}"}}"#)),
    )
}

/// Makes `old` into `new` and keeps `same` as it is, for any file. It fails
/// as the test of a failure does, so that `publish` is built once.
fn make() -> impl FnMut(&str, Option<&[u8]>) -> Result<Option<Vec<u8>>, &'static str> {
    |_, there| {
        Ok(match there {
            Some(b"same") => Some(b"same".to_vec()),
            _ => Some(b"new".to_vec()),
        })
    }
}

/// What makes a file's bytes in these tests.
type Make<'m> = dyn FnMut(&str, Option<&[u8]>) -> Result<Option<Vec<u8>>, &'static str> + Send + 'm;

type Done<'e> = Result<Published, PublishError<&'e str>>;

/// What publishing `paths` as `settings` say comes to, as the account
/// `reef`, each file made by `make`, where `http` answers.
fn publish(
    http: &ScriptedHttp,
    settings: &Publish,
    paths: &[String],
    make: &mut Make<'_>,
) -> Done<'static> {
    let repository = repository();
    let done = reef_store::publish(http, &repository, "reef", settings, paths, make);
    let done = answered(done).unwrap();
    http.finish().unwrap();
    done
}

fn paths(paths: &[&str]) -> Vec<String> {
    paths.iter().copied().map(str::to_owned).collect()
}

#[test]
fn files_that_change_are_committed_straight_onto_the_base() {
    let http = ScriptedHttp::default();
    let http = file(http, "main", "lang/a.json", Some(("b2xk", "r1")));
    let http = file(http, "main", "lang/b.json", None);
    let http = file(http, "main", "lang/c.json", Some(("c2FtZQ==", "r3")));
    let http = file(http, "main", "lang/d.json", None);
    let http = committed(http, "c6");
    let mut leave = |path: &str, there: Option<&[u8]>| match path {
        "lang/d.json" => Ok(None),
        _ => make()(path, there),
    };
    let all = paths(&["lang/a.json", "lang/b.json", "lang/c.json", "lang/d.json"]);
    let settings = settings(Onto::Commit, Some("main"));
    let done = publish(&http, &settings, &all, &mut leave).unwrap();
    assert_eq!(
        done,
        Published::Committed {
            branch: "main".to_owned(),
            commits: vec!["c6".to_owned()],
        }
    );
    let commit = http.sent().pop().unwrap();
    let body: serde_json::Value = serde_json::from_slice(&commit.body).unwrap();
    assert_eq!(body["commit_message"], "Update the translations");
    // `a` replaces its revision, `b` is made, and `c` and `d` are left be.
    let actions: Vec<(&str, &str, Option<&str>)> = body["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| {
            let text = |name: &str| action[name].as_str();
            (
                text("action").unwrap(),
                text("file_path").unwrap(),
                text("last_commit_id"),
            )
        })
        .collect();
    assert_eq!(
        actions,
        [
            ("update", "lang/a.json", Some("r1")),
            ("create", "lang/b.json", None)
        ]
    );
}

#[test]
fn the_default_branch_is_the_base_where_none_is_named() {
    let details = r#"{"id": 9, "path": "app", "path_with_namespace": "acme/app", "web_url": "https://gitlab.com/acme/app", "visibility": "private", "default_branch": "trunk"}"#;
    let http = ScriptedHttp::default().answering(Method::Get, API, answer(200, details));
    let http = file(http, "trunk", "a.json", Some(("c2FtZQ==", "r1")));
    let settings = settings(Onto::Commit, None);
    let done = publish(&http, &settings, &paths(&["a.json"]), &mut make());
    assert_eq!(done.unwrap(), Published::Unchanged);

    // A repository that is not there names no branch.
    let http = ScriptedHttp::default().answering(Method::Get, API, answer(404, "{}"));
    let error = publish(&http, &settings, &[], &mut make()).unwrap_err();
    assert!(matches!(error, PublishError::NoBase(None)), "{error:?}");
    assert_eq!(
        error.to_string(),
        "the repository names no default branch to publish into; set `[publish] base`"
    );
}

const HEAD: &str = "reef/translations";
const URL: &str = "https://gitlab.com/acme/app/-/merge_requests/4";
const TEXT: &str = "The translations Reef keeps, exported into their files.\n\nA later `reef publish` brings `reef/translations` and this pull request up to date.\n\n<!-- reef-publish -->";

/// The pull request `reef` opened, holding `text`.
fn pull(text: &str) -> String {
    serde_json::json!({
        "id": 1000, "iid": 4, "title": "Update the translations", "description": text,
        "state": "opened", "web_url": URL, "author": {"username": "reef"}, "draft": false,
        "merged_at": null, "closed_at": null, "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z", "source_branch": HEAD, "target_branch": "main",
        "sha": "ccc", "labels": []
    })
    .to_string()
}

/// What GitLab lists of the open pull requests from the branch.
fn pulls(http: ScriptedHttp, status: u16, listed: &str) -> ScriptedHttp {
    let url = format!(
        "{API}/merge_requests?state=opened&source_branch=reef%2Ftranslations&order_by=updated_at&sort=desc&per_page=100"
    );
    http.answering(Method::Get, url, answer(status, listed))
}

fn opened(http: ScriptedHttp, status: u16, body: &str) -> ScriptedHttp {
    http.answering(
        Method::Post,
        format!("{API}/merge_requests"),
        answer(status, body),
    )
}

/// A base whose `a.json` would change, and the branch made from it.
fn branched() -> ScriptedHttp {
    let http = file(
        ScriptedHttp::default(),
        "main",
        "a.json",
        Some(("b2xk", "r1")),
    );
    let http = branch(branch(http, HEAD, false), "main", true);
    let made = format!("{API}/repository/branches?branch=reef%2Ftranslations&ref={SHA}");
    let there = format!(r#"{{"name": "{HEAD}", "commit": {{"id": "{SHA}"}}}}"#);
    let http = http.answering(Method::Post, made, answer(201, &there));
    file(http, HEAD, "a.json", Some(("b2xk", "r1")))
}

/// The same base, the branch there and holding `held` of `a.json`.
fn there(held: &str) -> ScriptedHttp {
    let http = file(
        ScriptedHttp::default(),
        "main",
        "a.json",
        Some(("b2xk", "r1")),
    );
    file(branch(http, HEAD, true), HEAD, "a.json", Some((held, "r2")))
}

fn pulling(http: &ScriptedHttp) -> Done<'static> {
    let settings = settings(Onto::Pull, Some("main"));
    publish(http, &settings, &paths(&["a.json"]), &mut make())
}

fn pulled(commits: &[&str], opened: bool) -> Published {
    Published::Pulled {
        branch: HEAD.to_owned(),
        commits: paths(commits),
        url: URL.to_owned(),
        opened,
    }
}

/// `new` and `old`, as GitLab writes the bytes of a file.
const NEW: &str = "bmV3";
const OLD: &str = "b2xk";

#[test]
fn a_pull_request_is_opened_from_a_branch_made_for_it() {
    let http = pulls(committed(branched(), "c7"), 200, "[]");
    let http = opened(http, 201, &pull(TEXT));
    assert_eq!(pulling(&http).unwrap(), pulled(&["c7"], true));
    let asked: serde_json::Value =
        serde_json::from_slice(&http.sent().pop().unwrap().body).unwrap();
    assert_eq!(asked["description"], TEXT);
    assert_eq!(asked["target_branch"], "main");
}

#[test]
fn a_later_run_brings_its_branch_and_its_pull_request_up_to_date() {
    // The pull request says what it said before: only the branch moves on.
    let listed = format!("[{}]", pull(TEXT));
    let http = pulls(committed(there(OLD), "c8"), 200, &listed);
    assert_eq!(pulling(&http).unwrap(), pulled(&["c8"], false));
    // One whose text is another run's is edited, and the branch let be.
    let older = format!("[{}]", pull("Older.\n\n<!-- reef-publish -->"));
    let http = pulls(there(NEW), 200, &older).answering(
        Method::Put,
        format!("{API}/merge_requests/4"),
        answer(200, &pull(TEXT)),
    );
    assert_eq!(pulling(&http).unwrap(), pulled(&[], false));
    // Both as they should be, nothing is done.
    let http = pulls(there(NEW), 200, &listed);
    assert_eq!(pulling(&http).unwrap(), Published::Unchanged);
}

#[test]
fn a_pull_request_an_earlier_run_could_not_open_is_opened() {
    let http = opened(pulls(there(NEW), 200, "[]"), 201, &pull(TEXT));
    assert_eq!(pulling(&http).unwrap(), pulled(&[], true));
}

#[test]
fn a_pull_request_that_is_not_kept_is_said_with_what_was_committed() {
    let refused = r#"{"message": "403 Forbidden"}"#;
    let http = opened(pulls(committed(branched(), "c7"), 200, "[]"), 403, refused);
    let error = pulling(&http).unwrap_err();
    assert!(
        matches!(&error, PublishError::NoPull { commits, error: Some(error), .. }
            if *commits == ["c7"] && error.kind() == "forbidden"),
        "{error:?}"
    );
    let said = error.to_string();
    let start = "`reef/translations` is committed, but its pull request is not kept: ";
    assert!(said.starts_with(start), "{said}");
    let http = pulls(
        committed(branched(), "c7"),
        404,
        r#"{"message": "404 Not Found"}"#,
    );
    let said = pulling(&http).unwrap_err().to_string();
    assert_eq!(
        said,
        format!("{start}the forge shows none; let the token read and write them")
    );
}

#[test]
fn a_base_that_holds_it_all_gets_no_branch_and_no_pull_request() {
    let http = file(
        ScriptedHttp::default(),
        "main",
        "a.json",
        Some(("c2FtZQ==", "r1")),
    );
    assert_eq!(pulling(&http).unwrap(), Published::Unchanged);
}

#[test]
fn a_base_that_is_not_there_is_named() {
    let http = file(ScriptedHttp::default(), "develop", "a.json", None);
    let http = branch(branch(http, HEAD, false), "develop", false);
    let settings = settings(Onto::Pull, Some("develop"));
    let error = publish(&http, &settings, &paths(&["a.json"]), &mut make()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "there is no branch `develop` to publish into; set `[publish] base`"
    );
}

#[test]
fn a_file_that_cannot_be_exported_or_a_forge_that_refuses_stops_it() {
    let http = file(ScriptedHttp::default(), "main", "a.json", None);
    let settings = settings(Onto::Commit, Some("main"));
    let mut refuse = |_: &str, _: Option<&[u8]>| Err::<Option<Vec<u8>>, _>("not JSON");
    let error = publish(&http, &settings, &paths(&["a.json"]), &mut refuse).unwrap_err();
    assert_eq!(
        error.to_string(),
        "not everything was published: what `a.json` should hold was not told: not JSON"
    );
    let error: &dyn std::error::Error = &error;
    assert!(error.source().is_none());

    let http = file(ScriptedHttp::default(), "main", "a.json", None).answering(
        Method::Post,
        format!("{API}/repository/commits"),
        answer(403, r#"{"message": "403 Forbidden"}"#),
    );
    let error = publish(&http, &settings, &paths(&["a.json"]), &mut make()).unwrap_err();
    assert!(
        matches!(&error, PublishError::Unwritten { error, commits }
            if error.kind() == "forbidden" && commits.is_empty()),
        "{error:?}"
    );

    // The base itself, where it is asked for and refused.
    let settings = self::settings(Onto::Commit, None);
    let refused = answer(403, r#"{"message": "403 Forbidden"}"#);
    let http = ScriptedHttp::default().answering(Method::Get, API, refused);
    let error = publish(&http, &settings, &[], &mut make()).unwrap_err();
    assert!(
        error.to_string().starts_with("the forge did not take it: "),
        "{error}"
    );
}

#[test]
fn many_files_are_committed_a_hundred_at_a_time() {
    let all: Vec<String> = (0..=lunarlight_forge::MOST_CHANGED)
        .map(|n| format!("lang/{n}.json"))
        .collect();
    let mut http = ScriptedHttp::default();
    for path in &all {
        http = file(http, "main", path, None);
    }
    let http = committed(committed(http, "c1"), "c2");
    let settings = settings(Onto::Commit, Some("main"));
    let done = publish(&http, &settings, &all, &mut make());
    assert_eq!(
        done.unwrap(),
        Published::Committed {
            branch: "main".to_owned(),
            commits: vec!["c1".to_owned(), "c2".to_owned()],
        }
    );
}
