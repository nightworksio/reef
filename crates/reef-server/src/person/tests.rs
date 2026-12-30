use std::sync::Arc;

use http::{Method, StatusCode};
use lunarlight_moth::TestHost;

use crate::Server;
use crate::testing::{
    CHANGING, DUTCH, ENGLISH, PORT, Sent, ask, config, files, host, seen, server,
};

/// `reef edit`'s API on this machine.
fn edit() -> TestHost<Server> {
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    host(crate::local(crate::app(server, None).unwrap(), PORT))
}

/// What a request whose `Host` names another host is answered.
const MISDIRECTED: &str = r#"{"type":"about:blank","title":"Misdirected Request","status":421,"detail":"the request's Host names no host the application answers as","kind":"misdirected","message":{"title":{"id":"moth.title.misdirected_request","arguments":{}},"detail":{"id":"moth.refused.misdirected","arguments":{}}}}"#;

/// What a request from a page of another origin is answered.
const CROSS_ORIGIN: &str = r#"{"type":"about:blank","title":"Forbidden","status":403,"detail":"the request's Origin is neither the application's own nor one it lets in","kind":"cross_origin","message":{"title":{"id":"moth.title.forbidden","arguments":{}},"detail":{"id":"moth.refused.cross_origin","arguments":{}}}}"#;

/// What a change sent from another site without an `Origin` is answered.
const CROSS_SITE: &str = r#"{"type":"about:blank","title":"Forbidden","status":403,"detail":"the request was sent from another site","kind":"cross_origin","message":{"title":{"id":"moth.title.forbidden","arguments":{}},"detail":{"id":"signin.refused.cross_origin","arguments":{}}}}"#;

#[test]
fn a_request_that_names_another_host_reaches_nothing() {
    let host = edit();
    for named in ["localhost:7341", "127.0.0.1:7341", "[::1]:7341"] {
        let (status, _) = ask(&host, Method::GET, "/api/project", "", &[("host", named)]);
        assert_eq!(status, StatusCode::OK, "{named}");
    }
    // A page of a name that rebinds to this machine sends its own name.
    for named in [
        "attacker.example:7341",
        "attacker.example",
        "127.0.0.1:7342",
        "",
    ] {
        let refused = ask(&host, Method::GET, "/api/project", "", &[("host", named)]);
        let misdirected = (StatusCode::MISDIRECTED_REQUEST, MISDIRECTED.to_owned());
        assert_eq!(refused, misdirected, "{named}");
    }
    let refused = ask(
        &host,
        Method::GET,
        "/api/project",
        "",
        &[("origin", "http://attacker.example:7341")],
    );
    assert_eq!(refused, (StatusCode::FORBIDDEN, CROSS_ORIGIN.to_owned()));
}

#[test]
fn a_change_from_another_site_is_refused_on_every_route_that_changes_anything() {
    let host = edit();
    for (method, uri, body) in CHANGING {
        let method: Method = method.parse().unwrap();
        let elsewhere = [("origin", "https://attacker.example")];
        let refused = ask(&host, method.clone(), uri, body, &elsewhere);
        assert_eq!(
            refused,
            (StatusCode::FORBIDDEN, CROSS_ORIGIN.to_owned()),
            "{uri}"
        );
        // A browser that sends no `Origin` still says where the page is.
        let unsaid = [("origin", ""), ("sec-fetch-site", "cross-site")];
        let refused = ask(&host, method.clone(), uri, body, &unsaid);
        assert_eq!(
            refused,
            (StatusCode::FORBIDDEN, CROSS_SITE.to_owned()),
            "{uri}"
        );
        let same = [("origin", ""), ("sec-fetch-site", "same-origin")];
        let (status, answer) = ask(&host, method.clone(), uri, body, &same);
        assert_ne!(status, StatusCode::FORBIDDEN, "{uri}: {answer}");
        for page in ["http://localhost:7341", "http://[::1]:7341"] {
            let (status, answer) = ask(&host, method.clone(), uri, body, &[("origin", page)]);
            assert_ne!(status, StatusCode::FORBIDDEN, "{uri} from {page}: {answer}");
        }
    }
}

#[test]
fn the_one_person_on_this_machine_is_an_admin_of_every_language() {
    let host = edit();
    let moved = CHANGING[1];
    let (status, body) = ask(&host, Method::POST, moved.1, &seen(&host, moved.2), &[]);
    assert_eq!(
        (status, body.as_str()),
        (
            StatusCode::OK,
            r#"{"outcome":"written","state":"reviewed","warnings":[]}"#
        )
    );
}

/// What the server on the native host answers a `GET` of `path` naming
/// `named` as its host, as the status line and the body.
async fn asked(address: std::net::SocketAddr, path: &str, named: &str) -> (String, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nhost: {named}\r\nconnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let status = head.lines().next().unwrap().to_owned();
    (status, body.to_owned())
}

#[tokio::test(flavor = "current_thread")]
async fn the_native_host_serves_it_on_this_machine_alone() {
    use lunarlight_moth_tokio::{Backend, Config, Host};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    let app = crate::local(crate::app(server, None).unwrap(), address.port());
    let native = Host::open(Config::new(Backend::Memory)).await.unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let serving = native.serve_on(app, listener, async {
        stopped.await.ok();
    });
    let asking = async {
        let here = format!("127.0.0.1:{}", address.port());
        let answered = asked(address, "/api/project", &here).await;
        let rebound = asked(address, "/api/project", "attacker.example").await;
        stop.send(()).ok();
        (answered, rebound)
    };
    let (outcome, (answered, rebound)) = tokio::join!(serving, asking);
    outcome.unwrap();
    assert_eq!(answered.0, "HTTP/1.1 200 OK");
    assert_eq!(
        answered.1,
        r#"{"source":"en","direction":"ltr","locales":[{"locale":"nl","direction":"ltr","states":["missing","outdated","machine","reviewed","approved"],"may":{"translate":true,"review":true,"approve":true},"again":[]}]}"#
    );
    assert_eq!(
        rebound,
        (
            "HTTP/1.1 421 Misdirected Request".to_owned(),
            MISDIRECTED.to_owned()
        )
    );
}
