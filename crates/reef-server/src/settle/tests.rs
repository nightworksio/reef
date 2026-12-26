use std::sync::Arc;

use http::{Method, StatusCode};
use lunarlight_files::{Below, Files, FilesError, Kept};
use lunarlight_moth::TestHost;
use lunarlight_testkit::{FakeFiles, answered};
use reef_workflow::Person;

use crate::Server;
use crate::testing::{
    As, DUTCH, ENGLISH, NOW, Sent, UNDONE, Unwritable, ask, config, files, host, person, problem,
    server, text,
};

const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";

/// `Hello`, moved to `machine` on one branch and to `reviewed` on another.
fn twice() -> String {
    format!(
        "{}\n{}\n",
        r#"{"key":"Hello","state":"machine","by":"engine:deepl"}"#,
        r#"{"key":"Hello","state":"reviewed","by":"person:ana"}"#
    )
}

fn project(sidecar: &str) -> Arc<FakeFiles> {
    files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (SIDECAR, sidecar),
    ])
}

fn hosted(server: Server, who: Person) -> TestHost<Server> {
    host(crate::app(server, None).unwrap().admitting(As(who)))
}

fn settle(host: &TestHost<Server>, state: &str) -> (StatusCode, String) {
    let body =
        format!(r#"{{"locale":"nl","path":"lang/nl.json","key":"Hello","state":"{state}"}}"#);
    ask(host, Method::POST, "/api/conflicts/settle", &body, &[])
}

#[test]
fn a_key_moved_on_two_branches_takes_one_of_the_standings_it_was_given() {
    let files = project(&twice());
    let reviewer = hosted(
        server(config(""), &files, &Arc::new(Sent::default())),
        person("bo", &["reviewer"]),
    );
    assert_eq!(
        settle(&reviewer, "approved"),
        problem(
            400,
            17,
            "Not a choice",
            "`Hello` is not settled in `approved`.",
            UNDONE,
            "Choose one of `machine`, `reviewed`."
        )
    );
    assert_eq!(
        settle(&reviewer, "reviewed"),
        (StatusCode::OK, r#"{"state":"reviewed"}"#.to_owned())
    );
    // As it was given, by whom it was given.
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        "{\"key\":\"Hello\",\"state\":\"reviewed\",\"by\":\"person:ana\"}\n"
    );
    // It is in conflict no more.
    assert_eq!(
        settle(&reviewer, "reviewed"),
        problem(
            404,
            16,
            "No such conflict",
            "`Hello` in `lang/nl.json` is in no conflict.",
            UNDONE,
            "Name a key the conflicts of its language list."
        )
    );
}

#[test]
fn a_conflict_is_a_reviewer_s_to_settle_and_written_over_by_nobody() {
    let files = project(&twice());
    let translator = hosted(
        server(config(""), &files, &Arc::new(Sent::default())),
        person("ana", &["translator"]),
    );
    assert_eq!(
        settle(&translator, "reviewed"),
        problem(
            403,
            15,
            "Not a reviewer of the language",
            "A conflict in `nl` is settled by a reviewer of it.",
            UNDONE,
            "Ask a reviewer of the language to settle it."
        )
    );
    assert_eq!(text(&files, SIDECAR).unwrap(), twice());
    // A record that cannot be written is said, and kept as it was.
    let mut unwritable = server(config(""), &files, &Arc::new(Sent::default()));
    unwritable.files = Arc::new(Unwritable(Arc::clone(&files), SIDECAR));
    assert_eq!(
        settle(&hosted(unwritable, person("bo", &["admin"])), "machine"),
        problem(
            500,
            5,
            "A file could not be written",
            "The record of `lang/nl.json` could not be read or written.",
            "Nothing was written: the record is as it was.",
            "Make the record readable and writable, and settle it again."
        )
    );
    assert_eq!(text(&files, SIDECAR).unwrap(), twice());
}

/// Files in which someone settles `Hello` themselves, once its record was
/// read for its conflict and before it is written.
struct Settling(Arc<FakeFiles>, std::sync::atomic::AtomicBool);

impl Files for Settling {
    fn read(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        let read = answered(self.0.read(path, most)).unwrap();
        if path.as_str() == SIDECAR && !self.1.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let settled = b"{\"key\":\"Hello\",\"state\":\"approved\",\"by\":\"person:cy\"}\n";
            answered(self.0.write(path, settled.to_vec(), Kept::SHARED))
                .unwrap()
                .unwrap();
        }
        std::future::ready(read)
    }

    fn write(
        &self,
        path: &Below,
        contents: Vec<u8>,
        kept: Kept,
    ) -> impl Future<Output = Result<(), FilesError>> + Send {
        self.0.write(path, contents, kept)
    }

    fn remove(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
        self.0.remove(path)
    }
}

#[test]
fn a_record_that_moved_since_its_conflict_was_read_is_not_written_over() {
    let files = project(&twice());
    let mut settling = server(config(""), &files, &Arc::new(Sent::default()));
    settling.files = Arc::new(Settling(
        Arc::clone(&files),
        std::sync::atomic::AtomicBool::default(),
    ));
    assert_eq!(
        settle(&hosted(settling, person("bo", &["admin"])), "machine"),
        problem(
            409,
            18,
            "It moved since",
            "The record of `Hello` changed since its conflict was read.",
            "Nothing was written over.",
            "Read its conflict again, and choose from what it is now."
        )
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        "{\"key\":\"Hello\",\"state\":\"approved\",\"by\":\"person:cy\"}\n"
    );
}

const PO: &str = "[[catalog]]\nformat = \"po\"\npath = \"po/{locale}.po\"\n";

#[test]
fn a_record_that_disagrees_with_its_file_follows_the_file() {
    let record = r#"{"key":"Hello","state":"approved","by":"person:ana"}"#;
    let files = files(&[
        ("po/en.po", "msgid \"Hello\"\nmsgstr \"Hello\"\n"),
        ("po/nl.po", "#, fuzzy\nmsgid \"Hello\"\nmsgstr \"Hallo\"\n"),
        (".reef/state/nl/po/nl.po.jsonl", &format!("{record}\n")),
    ]);
    let host = hosted(
        server(config(PO), &files, &Arc::new(Sent::default())),
        person("bo", &["reviewer"]),
    );
    let (status, body) = ask(&host, Method::GET, "/api/conflicts?locale=nl", "", &[]);
    assert_eq!(
        (status, body.as_str()),
        (
            StatusCode::OK,
            r#"[{"path":"po/nl.po","what":"the file says `Hello` is `machine`, and the record `approved`; choose where it stands"}]"#
        )
    );
    let settle = |state: &str| {
        let body =
            format!(r#"{{"locale":"nl","path":"po/nl.po","key":"Hello","state":"{state}"}}"#);
        ask(&host, Method::POST, "/api/conflicts/settle", &body, &[])
    };
    let unchosen = |detail: &str| {
        problem(
            400,
            17,
            "Not a choice",
            detail,
            UNDONE,
            "Choose one of `machine`.",
        )
    };
    assert_eq!(
        settle("approved"),
        unchosen(
            "`Hello` is not settled in `approved`; to keep the record's, choose the file's and move it back in Reef."
        )
    );
    assert_eq!(
        settle("reviewed"),
        unchosen("`Hello` is not settled in `reviewed`.")
    );
    assert_eq!(
        settle("machine"),
        (StatusCode::OK, r#"{"state":"machine"}"#.to_owned())
    );
    // Who chose it moved it; who wrote it is as the record said.
    assert_eq!(
        text(&files, ".reef/state/nl/po/nl.po.jsonl").unwrap(),
        format!(
            "{{\"key\":\"Hello\",\"state\":\"machine\",\"by\":\"person:bo\",\"author\":\"person:ana\",\"at\":\"{NOW}\"}}\n"
        )
    );
}
