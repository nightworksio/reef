use std::sync::Arc;

use http::{Method, Request, StatusCode};
use lunarlight_testkit::answered;
use reef_engines::project::{Pictures, Taken};
use reef_model::Key;

use crate::testing::{
    As, DUTCH, ENGLISH, HOST, Sent, UNDONE, ask, config, files, host, person, problem, server,
};

const INDEX: &str = ".reef/screens/index.json";
const CONTEXT: &str = "/api/message/context?locale=nl&path=lang/nl.json&key=Bye";

#[test]
fn a_message_says_its_picture_which_is_answered_as_one_and_as_nothing_else() {
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let taken = Taken {
        key: Key::new("Bye"),
        page: "/login".to_owned(),
        whole: false,
        png: b"<svg onload=alert(1)>".to_vec(),
    };
    answered(Pictures::keep(&files, vec![taken], true))
        .unwrap()
        .unwrap();
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    // Whoever is admitted reads, with no role too.
    let app = crate::app(server, None).unwrap();
    let host = host(app.before(As(person("ana", &[]))));

    let (_, context) = ask(&host, Method::GET, CONTEXT, "", &[]);
    let context: serde_json::Value = serde_json::from_str(&context).unwrap();
    let picture = &context["picture"];
    let shown = (&picture["page"], &picture["whole"]);
    assert_eq!(shown, (&"/login".into(), &false.into()));
    let digest = picture["digest"].as_str().unwrap();

    let request = Request::builder().header("host", HOST);
    let request = request.uri(format!("/api/picture?digest={digest}"));
    let answer = answered(host.answer(request.body(Vec::new()).unwrap())).unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let said = |name: &str| answer.headers()[name].to_str().unwrap();
    assert_eq!(said("content-type"), "image/png");
    assert_eq!(said("x-content-type-options"), "nosniff");
    assert_eq!(answer.body(), b"<svg onload=alert(1)>");

    let hello = CONTEXT.replace("Bye", "Hello");
    let (_, context) = ask(&host, Method::GET, &hello, "", &[]);
    assert!(!context.contains("picture"), "{context}");
    let none = problem(
        404,
        21,
        "No such picture",
        "The project keeps no such picture.",
        UNDONE,
        "Read the message again: its picture may have been taken anew.",
    );
    for digest in ["?digest=abc", "?digest=../../lang/en", "?digest=", ""] {
        let uri = format!("/api/picture{digest}");
        assert_eq!(ask(&host, Method::GET, &uri, "", &[]), none, "{uri}");
    }
}

#[test]
fn an_index_that_does_not_read_keeps_nothing_else_from_whoever_translates() {
    let files = files(&[("lang/en.json", ENGLISH), (INDEX, "{")]);
    let server = server(config(""), &files, &Arc::new(Sent::default()));
    let app = crate::app(server, None).unwrap();
    let host = host(app.before(As(person("ana", &[]))));
    let (status, context) = ask(&host, Method::GET, CONTEXT, "", &[]);
    assert_eq!(status, StatusCode::OK, "{context}");
    assert!(!context.contains("picture"), "{context}");
    let (status, said) = ask(&host, Method::GET, "/api/picture?digest=abc", "", &[]);
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(said.contains("REEF-SERVER-4"), "{said}");
    assert!(said.contains("take the pictures again"), "{said}");
}
