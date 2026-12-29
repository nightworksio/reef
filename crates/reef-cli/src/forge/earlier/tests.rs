use lunarlight_http::Method;
use lunarlight_testkit::ScriptedHttp;

use super::super::tests::{API, SHA, answer, content, now, upstream};
use super::*;

/// A timer that is over at once.
struct AtOnce;

impl Timer for AtOnce {
    async fn sleep(&self, _: Duration) {}
}

const TIP: &str = "89abcdef0123456789abcdef0123456789abcdef";

/// Where `reef/x` stands, and the script it was read by, all of it.
fn stands(http: &ScriptedHttp) -> Result<Earlier, String> {
    let earlier = now(upstream().earlier(http, &AtOnce, "reef/x", None));
    http.finish().unwrap();
    earlier
}

/// `reef/x` at [`TIP`], with `pulls` of it.
fn branch(pulls: &str) -> ScriptedHttp {
    let tip = format!(r#"{{"name":"reef/x","commit":{{"sha":"{TIP}"}}}}"#);
    ScriptedHttp::default()
        .answering(
            Method::Get,
            format!("{API}/branches/reef%2Fx"),
            answer(200, &tip),
        )
        .answering(
            Method::Get,
            format!(
                "{API}/pulls?state=all&head=acme:reef%2Fx&sort=updated&direction=desc&per_page=100"
            ),
            answer(200, pulls),
        )
}

/// A pull request of `reef/x` into `base`, at [`TIP`], open or merged.
fn pull(base: &str, body: &str, open: bool) -> String {
    let (state, merged) = if open {
        ("open", "null")
    } else {
        ("closed", "\"2026-12-23T10:00:00Z\"")
    };
    format!(
        r#"[{{"number":7,"title":"Translations from Reef","body":"{body}","html_url":"https://github.com/acme/app/pull/7","state":"{state}","created_at":"2026-12-22T10:00:00Z","merged_at":{merged},"base":{{"ref":"{base}"}},"head":{{"ref":"reef/x","sha":"{TIP}"}}}}]"#
    )
}

const OURS: &str = "Translated <!-- reef-translate -->";

/// `http`, which then compares `head` with `base`.
fn compared(http: ScriptedHttp, base: &str, ahead: u64, behind: u64) -> ScriptedHttp {
    http.answering(
        Method::Get,
        format!("{API}/compare/{base}...reef%2Fx?per_page=1"),
        answer(
            200,
            &format!(r#"{{"status":"x","ahead_by":{ahead},"behind_by":{behind}}}"#),
        ),
    )
}

/// `http`, which then lists `files` as what the pull request changes.
fn changing(http: ScriptedHttp, files: &str) -> ScriptedHttp {
    http.answering(
        Method::Get,
        format!("{API}/pulls/7/files?per_page=100"),
        answer(200, files),
    )
}

#[test]
fn a_branch_that_is_not_there_is_to_be_made() {
    let http = ScriptedHttp::default().answering(
        Method::Get,
        format!("{API}/branches/reef%2Fx"),
        answer(404, ""),
    );
    assert_eq!(stands(&http), Ok(Earlier::default()));
}

#[test]
fn a_run_goes_on_from_what_its_open_pull_request_holds() {
    let http = compared(branch(&pull("main", OURS, true)), "main", 2, 0);
    let http = changing(
        http,
        r#"[{"filename":"de.json","status":"modified"},
            {"filename":"new.json","status":"renamed","previous_filename":"old.json"},
            {"filename":"gone.json","status":"removed"}]"#,
    )
    .answering(
        Method::Get,
        format!("{API}/contents/de.json?ref=reef%2Fx"),
        answer(200, &content("{\"b\": \"B\"}", "r1")),
    )
    .answering(
        Method::Get,
        format!("{API}/contents/new.json?ref=reef%2Fx"),
        answer(200, &content("{}", "r2")),
    );
    let earlier = stands(&http).unwrap();
    let url = "https://github.com/acme/app/pull/7".to_owned();
    assert!(earlier.there);
    assert_eq!(earlier.pull, Some((7, url)));
    let held = |text: &str| Some(text.as_bytes().to_vec());
    assert_eq!(
        earlier.holds,
        Instead::from([
            ("de.json".to_owned(), held("{\"b\": \"B\"}")),
            ("gone.json".to_owned(), None),
            ("new.json".to_owned(), held("{}")),
            ("old.json".to_owned(), None),
        ])
    );
    let paths = ["a.json", "de.json", "gone.json", "old.json"].map(str::to_owned);
    assert_eq!(
        earlier.paths(paths.to_vec()),
        ["a.json", "de.json", "new.json"]
    );
}

#[test]
fn a_branch_behind_is_brought_up_to_date_first() {
    let behind = || {
        compared(branch(&pull("main", OURS, true)), "main", 2, 3).answering(
            Method::Put,
            format!("{API}/pulls/7/update-branch"),
            answer(202, r#"{"message":"Updating pull request branch."}"#),
        )
    };
    let http = compared(compared(behind(), "main", 2, 3), "main", 3, 0);
    let http = changing(http, "[]");
    let earlier = stands(&http).unwrap();
    assert_eq!(earlier.holds, Instead::new());
    let sent = http.sent();
    let update = sent.iter().find(|sent| sent.method == Method::Put).unwrap();
    // Refused where somebody pushed since it was read.
    let body = String::from_utf8(update.body.clone()).unwrap();
    assert_eq!(body, format!(r#"{{"expected_head_sha":"{TIP}"}}"#));

    let waited = (0..LOOKS).fold(behind(), |http, _| compared(http, "main", 2, 3));
    assert_eq!(
        stands(&waited),
        Err("the forge has not brought `reef/x` up to date with `main` yet; run again".to_owned())
    );
}

#[test]
fn a_branch_that_cannot_be_brought_up_to_date_stops_the_run() {
    let refused = |status, message: &str| {
        compared(branch(&pull("main", OURS, true)), "main", 2, 3).answering(
            Method::Put,
            format!("{API}/pulls/7/update-branch"),
            answer(status, &format!(r#"{{"message":"{message}"}}"#)),
        )
    };
    assert_eq!(
        stands(&refused(422, "merge conflict between base and head")),
        Err(
            "`reef/x` conflicts with `main`, and is left as it is: settle that in its pull \
             request, and run again"
                .to_owned()
        )
    );
    let why = stands(&refused(403, "no")).unwrap_err();
    assert!(
        why.starts_with("`reef/x` cannot be brought up to date with `main`: "),
        "{why}"
    );
}

#[test]
fn a_list_of_files_that_is_not_whole_stops_the_run() {
    let http = compared(branch(&pull("main", OURS, true)), "main", 2, 0).answering(
        Method::Get,
        format!("{API}/pulls/7/files?per_page=100"),
        answer(404, ""),
    );
    assert_eq!(
        stands(&http),
        Err("the forge does not list every file `reef/x` changes".to_owned())
    );
}

#[test]
fn a_forge_that_refuses_on_the_way_stops_the_run_and_says_where() {
    let refusing = |http: ScriptedHttp, path: &str| {
        http.answering(Method::Get, format!("{API}/{path}"), answer(500, ""))
    };
    let open = || branch(&pull("main", OURS, true));
    let listed = r#"[{"filename":"de.json","status":"modified"}]"#;
    for (http, said) in [
        (
            refusing(open(), "compare/main...reef%2Fx?per_page=1"),
            "`reef/x` compared with `main`: ",
        ),
        (
            refusing(compared(open(), "main", 2, 0), "pulls/7/files?per_page=100"),
            "the files `reef/x` changes: ",
        ),
        (
            refusing(
                changing(compared(open(), "main", 2, 0), listed),
                "contents/de.json?ref=reef%2Fx",
            ),
            "de.json on `reef/x`: ",
        ),
        (
            refusing(
                branch(&pull("main", OURS, false)),
                &format!("compare/{SHA}...reef%2Fx?per_page=1"),
            ),
            "the branch `reef/x`: ",
        ),
    ] {
        let why = stands(&http).unwrap_err();
        assert!(why.starts_with(said), "{why}");
    }
}

#[test]
fn a_branch_whose_pull_request_was_merged_is_used_again() {
    let merged = || branch(&pull("main", OURS, false));
    let http = compared(merged(), SHA, 0, 4).answering(
        Method::Patch,
        format!("{API}/git/refs/heads/reef/x"),
        answer(
            200,
            &format!(r#"{{"ref":"refs/heads/reef/x","object":{{"sha":"{SHA}"}}}}"#),
        ),
    );
    let earlier = stands(&http).unwrap();
    assert!(earlier.there);
    assert_eq!(earlier.pull, None);
    let sent = http.sent();
    let moved = String::from_utf8(sent.last().unwrap().body.clone()).unwrap();
    assert!(!moved.contains("true"), "never by force: {moved}");

    // Squashed, so its own commits are nowhere else: somebody removes it.
    let why = stands(&compared(merged(), SHA, 2, 4)).unwrap_err();
    assert!(why.contains("remove it where it was merged"), "{why}");
}

#[test]
fn a_branch_that_is_not_reefs_is_left_as_it_is() {
    for pulls in [
        "[]".to_owned(),
        // Somebody's own, and one of Reef's into another branch.
        pull("main", "Mine", true),
        pull("next", OURS, true),
        // Merged, and none of Reef's.
        pull("main", "Mine", false),
    ] {
        let why = stands(&branch(&pulls)).unwrap_err();
        assert!(
            why.starts_with("the branch `reef/x` is there already, with no pull request of Reef's"),
            "{why}"
        );
    }
}
