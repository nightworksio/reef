//! `reef publish`, against what GitLab answers.

use lunarlight_forge::{Api, Forge, Repository};
use lunarlight_http::{Headers, Method, Response};
use lunarlight_testkit::{ScriptedHttp, answered};
use reef_config::{Onto, Publish};
use reef_store::{PublishError, Published, publish};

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
    let done = answered(publish(&http, &repository(), &settings, &all, &mut leave)).unwrap();
    assert_eq!(
        done,
        Ok(Published::Committed {
            branch: "main".to_owned(),
            commits: vec!["c6".to_owned()],
        })
    );
    http.finish().unwrap();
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
    let done = answered(publish(
        &http,
        &repository(),
        &settings,
        &paths(&["a.json"]),
        &mut make(),
    ));
    assert_eq!(done.unwrap(), Ok(Published::Unchanged));
    http.finish().unwrap();

    // A repository that is not there names no branch.
    let http = ScriptedHttp::default().answering(Method::Get, API, answer(404, "{}"));
    let done = answered(publish(&http, &repository(), &settings, &[], &mut make())).unwrap();
    let error = done.unwrap_err();
    assert_eq!(error, PublishError::NoBase(None));
    assert_eq!(
        error.to_string(),
        "the repository names no default branch to publish into; set `[publish] base`"
    );
    http.finish().unwrap();
}

#[test]
fn a_pull_request_is_opened_from_a_branch_made_for_it() {
    let http = branch(ScriptedHttp::default(), "reef/translations", false);
    let http = file(http, "main", "a.json", Some(("b2xk", "r1")));
    let http = branch(http, "main", true);
    let made = format!("{API}/repository/branches?branch=reef%2Ftranslations&ref={SHA}");
    let http = http.answering(
        Method::Post,
        made,
        answer(
            201,
            &format!(r#"{{"name": "reef/translations", "commit": {{"id": "{SHA}"}}}}"#),
        ),
    );
    let http = committed(http, "c7");
    let opened = r#"{"id": 1000, "iid": 4, "title": "Update the translations", "description": null, "state": "opened", "web_url": "https://gitlab.com/acme/app/-/merge_requests/4", "author": {"username": "reef"}, "draft": false, "merged_at": null, "closed_at": null, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z", "source_branch": "reef/translations", "target_branch": "main", "sha": "ccc", "labels": []}"#;
    let http = http.answering(
        Method::Post,
        format!("{API}/merge_requests"),
        answer(201, opened),
    );
    let settings = settings(Onto::Pull, Some("main"));
    let done = answered(publish(
        &http,
        &repository(),
        &settings,
        &paths(&["a.json"]),
        &mut make(),
    ));
    assert_eq!(
        done.unwrap(),
        Ok(Published::Opened {
            branch: "reef/translations".to_owned(),
            commits: vec!["c7".to_owned()],
            url: "https://gitlab.com/acme/app/-/merge_requests/4".to_owned(),
        })
    );
    http.finish().unwrap();
}

#[test]
fn a_branch_that_is_there_is_committed_onto_without_another_pull_request() {
    let http = branch(ScriptedHttp::default(), "reef/translations", true);
    let http = file(http, "reef/translations", "a.json", Some(("b2xk", "r1")));
    let http = committed(http, "c8");
    let settings = settings(Onto::Pull, Some("main"));
    let done = answered(publish(
        &http,
        &repository(),
        &settings,
        &paths(&["a.json"]),
        &mut make(),
    ));
    assert_eq!(
        done.unwrap(),
        Ok(Published::Onto {
            branch: "reef/translations".to_owned(),
            commits: vec!["c8".to_owned()],
        })
    );
    http.finish().unwrap();
}

#[test]
fn nothing_to_publish_makes_no_branch() {
    let http = branch(ScriptedHttp::default(), "reef/translations", false);
    let http = file(http, "main", "a.json", Some(("c2FtZQ==", "r1")));
    let settings = settings(Onto::Pull, Some("main"));
    let done = answered(publish(
        &http,
        &repository(),
        &settings,
        &paths(&["a.json"]),
        &mut make(),
    ));
    assert_eq!(done.unwrap(), Ok(Published::Unchanged));
    http.finish().unwrap();
}

#[test]
fn a_base_that_is_not_there_is_named() {
    let http = branch(ScriptedHttp::default(), "reef/translations", false);
    let http = file(http, "develop", "a.json", None);
    let http = branch(http, "develop", false);
    let settings = settings(Onto::Pull, Some("develop"));
    let done = answered(publish(
        &http,
        &repository(),
        &settings,
        &paths(&["a.json"]),
        &mut make(),
    ));
    let error = done.unwrap().unwrap_err();
    assert_eq!(error, PublishError::NoBase(Some("develop".to_owned())));
    assert_eq!(
        error.to_string(),
        "there is no branch `develop` to publish into; set `[publish] base`"
    );
    http.finish().unwrap();
}

#[test]
fn a_file_that_cannot_be_exported_or_a_forge_that_refuses_stops_it() {
    let http = file(ScriptedHttp::default(), "main", "a.json", None);
    let settings = settings(Onto::Commit, Some("main"));
    let mut refuse = |_: &str, _: Option<&[u8]>| Err::<Option<Vec<u8>>, _>("not JSON");
    let done = answered(publish(
        &http,
        &repository(),
        &settings,
        &paths(&["a.json"]),
        &mut refuse,
    ));
    let error = done.unwrap().unwrap_err();
    assert_eq!(
        error,
        PublishError::Unexported {
            path: "a.json".to_owned(),
            error: "not JSON",
        }
    );
    assert_eq!(error.to_string(), "a.json: not JSON");
    let error: &dyn std::error::Error = &error;
    assert!(error.source().is_none());
    http.finish().unwrap();

    let http = file(ScriptedHttp::default(), "main", "a.json", None).answering(
        Method::Post,
        format!("{API}/repository/commits"),
        answer(403, r#"{"message": "403 Forbidden"}"#),
    );
    let done = answered(publish(
        &http,
        &repository(),
        &settings,
        &paths(&["a.json"]),
        &mut make(),
    ));
    let error = done.unwrap().unwrap_err();
    assert!(
        matches!(&error, PublishError::Forge(error) if error.kind() == "forbidden"),
        "{error:?}"
    );
    assert!(
        error.to_string().starts_with("the forge did not take it: "),
        "{error}"
    );
    http.finish().unwrap();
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
    let done = answered(publish(&http, &repository(), &settings, &all, &mut make()));
    assert_eq!(
        done.unwrap(),
        Ok(Published::Committed {
            branch: "main".to_owned(),
            commits: vec!["c1".to_owned(), "c2".to_owned()],
        })
    );
    http.finish().unwrap();
}
