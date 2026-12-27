use std::sync::Arc;

use http::{Request, StatusCode};
use lunarlight_moth::{Response, TestHost};
use lunarlight_testkit::answered;

use super::{PATHS, POLICY, Pages};
use crate::Server;
use crate::testing::{ENGLISH, HOST, PORT, Sent, config, files, host, server};

const PAGE: &[u8] = b"<!doctype html><title>Reef</title>";

const BUILT: &[(&str, &[u8])] = &[
    ("editor-1.css", b"body{}"),
    ("editor-1.js", b"start()"),
    ("editor-1.wasm", b"\0asm"),
    ("index.html", PAGE),
    ("mark-1.svg", b"<svg/>"),
    ("notes-1", b"notes"),
];

/// The API over a project, which nobody is admitted to, and `pages`.
fn over(pages: Pages) -> TestHost<Server> {
    let files = files(&[("lang/en.json", ENGLISH)]);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    host(pages.on(crate::app(server, None).unwrap()).unwrap())
}

/// What `host` answers a `GET` of `uri` that has the version `had`.
fn get(host: &TestHost<Server>, uri: &str, had: Option<&str>) -> Response {
    let mut request = Request::get(uri).header("host", HOST);
    if let Some(had) = had {
        request = request.header("if-none-match", had);
    }
    answered(host.answer(request.body(Vec::new()).unwrap())).unwrap()
}

fn header<'r>(response: &'r Response, name: &str) -> &'r str {
    let value = response.headers().get(name);
    value.map_or("", |value| value.to_str().unwrap())
}

/// What a page or file says of itself, whatever it is.
fn guarded(response: &Response) {
    let policies = response.headers().get_all("content-security-policy");
    let policies: Vec<_> = policies.iter().collect();
    // The one, and not the application's beside it.
    assert_eq!(policies, [POLICY]);
    assert_eq!(header(response, "x-frame-options"), "DENY");
    assert_eq!(header(response, "x-content-type-options"), "nosniff");
    assert_eq!(header(response, "referrer-policy"), "no-referrer");
}

#[test]
fn every_page_of_the_app_is_the_one_page_and_is_asked_for_again() {
    let host = over(Pages::new(BUILT));
    for path in PATHS {
        let path = path.replace("{locale}", "nl");
        let page = get(&host, &path, None);
        assert_eq!(page.status(), StatusCode::OK, "{path}");
        assert_eq!(page.body(), PAGE, "{path}");
        assert_eq!(header(&page, "content-type"), "text/html; charset=utf-8");
        assert_eq!(header(&page, "cache-control"), "no-cache");
        guarded(&page);
        let tag = header(&page, "etag").to_owned();
        for had in [tag.clone(), format!("\"other\", W/{tag}")] {
            let same = get(&host, &path, Some(&had));
            assert_eq!(same.status(), StatusCode::NOT_MODIFIED, "{had}");
            assert_eq!(same.body(), b"");
            assert_eq!(header(&same, "etag"), tag);
            guarded(&same);
        }
        assert_eq!(get(&host, &path, Some("\"other\"")).body(), PAGE);
    }
}

#[test]
fn a_file_named_by_its_content_is_kept_for_good() {
    let host = over(Pages::new(BUILT));
    for (name, media) in [
        ("editor-1.css", "text/css; charset=utf-8"),
        ("editor-1.js", "text/javascript; charset=utf-8"),
        ("editor-1.wasm", "application/wasm"),
        ("mark-1.svg", "image/svg+xml"),
        ("notes-1", "application/octet-stream"),
    ] {
        let file = get(&host, &format!("/assets/{name}"), None);
        assert_eq!(file.status(), StatusCode::OK, "{name}");
        assert_eq!(header(&file, "content-type"), media);
        let kept = "public, max-age=31536000, immutable";
        assert_eq!(header(&file, "cache-control"), kept);
        guarded(&file);
    }
}

#[test]
fn a_file_whose_name_no_path_holds_is_refused_as_the_host_starts() {
    let files = files(&[("lang/en.json", ENGLISH)]);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    let pages = Pages::new(&[("a b.js", b"")]);
    assert!(pages.on(crate::app(server, None).unwrap()).is_err());
}

#[test]
fn a_path_that_is_none_of_the_apps_is_not_found() {
    let host = over(Pages::new(BUILT));
    for path in [
        "/assets/none.js",
        "/assets/index.html",
        "/api/none",
        "/auth/none",
        "/none",
        "/queue",
    ] {
        let none = get(&host, path, None);
        assert_eq!(none.status(), StatusCode::NOT_FOUND, "{path}");
    }
    // What the pages show is the API's to answer, and it asks who asks.
    let project = get(&host, "/api/project", None);
    assert_eq!(project.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn a_host_built_without_the_editor_says_how_to_build_one() {
    let host = over(Pages::new(&[]));
    let page = get(&host, "/", None);
    assert_eq!(page.status(), StatusCode::OK);
    let said = String::from_utf8(page.body().clone()).unwrap();
    assert!(said.contains("built without the editor"), "{said}");
    assert!(said.contains("just editor"), "{said}");
    guarded(&page);
}

#[test]
fn the_pages_of_reef_edit_are_this_machines_alone_and_show_as_their_names() {
    let files = files(&[("lang/en.json", ENGLISH)]);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    let pages = Pages::new(BUILT);
    assert_eq!(
        format!("{pages:?}"),
        r#"Pages { assets: ["editor-1.css", "editor-1.js", "editor-1.wasm", "mark-1.svg", "notes-1"], .. }"#
    );
    let app = pages.on(crate::app(server, None).unwrap()).unwrap();
    let host = host(crate::local(app, PORT));
    assert_eq!(get(&host, "/", None).status(), StatusCode::OK);
    let rebound = Request::get("/").header("host", "attacker.example");
    let refused = answered(host.answer(rebound.body(Vec::new()).unwrap())).unwrap();
    assert_eq!(refused.status(), StatusCode::MISDIRECTED_REQUEST);
}
