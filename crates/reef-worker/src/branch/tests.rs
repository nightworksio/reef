use lunarlight_secret::Secret;
use lunarlight_testkit::answered;

use super::*;
use crate::testing::{Heard, Hub, TOKEN};
use crate::told::repository;

const PATHS: [(&str, &str); 8] = [
    (".github/lang/nl.json", "{}"),
    (".hidden.json", "{}"),
    ("lang/en-XA.json", "{}"),
    ("lang/en.json", "{}"),
    ("lang/nl.json", "old"),
    ("node_modules/a/lang/nl.json", "{}"),
    ("resources/target/a.json", "{}"),
    ("reef.toml", ""),
];

fn branch(hub: &Hub, name: &str, heard: &Heard) -> Branch<Hub> {
    branch_of(hub, name, heard, "")
}

/// The same, of a project with `more` in its `reef.toml`.
fn branch_of(hub: &Hub, name: &str, heard: &Heard, more: &str) -> Branch<Hub> {
    let token = Secret::new(TOKEN.to_owned());
    let api = Some("https://git.example/api/v1");
    let repository = repository("forgejo", api, "acme/app", token).unwrap();
    let files = BranchFiles::new(repository, name, hub.clone()).unwrap();
    let files = files.message("Update the translations").unwrap();
    let config = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n[[catalog]]\n\
                  format = \"laravel-json\"\npath = \"lang/{locale}.json\"\n";
    let config = reef_config::read("reef.toml", &format!("{config}{more}")).unwrap();
    Branch::new(Arc::new(files), config, heard.log())
}

fn written(path: &str, before: Option<&str>, after: &str) -> Written {
    Written {
        path: path.to_owned(),
        before: before.map(|text| text.as_bytes().to_vec()),
        after: after.as_bytes().to_vec(),
    }
}

fn changed(path: &str) -> Result<(), Uncommitted> {
    Err(Uncommitted::Changed(path.to_owned()))
}

#[test]
fn the_files_of_a_project_are_those_a_checkout_of_the_branch_lists() {
    let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
    let branch = branch(&hub, "translations", &heard);
    assert_eq!(
        answered(branch.paths()).unwrap().unwrap(),
        [".hidden.json", "lang/en.json", "lang/nl.json", "reef.toml"]
    );
    assert_eq!(heard.said(), Vec::<String>::new());
    // The branch is asked for its commit, whose tree is listed once.
    let asked = hub.asked();
    assert!(answered(branch.paths()).unwrap().is_ok());
    assert_eq!(hub.asked() - asked, 1);
}

#[test]
fn a_branch_of_more_files_than_a_page_is_listed_whole() {
    let paths: Vec<String> = (0..=PAGE).map(|at| format!("lang/{at:05}.txt")).collect();
    let files: Vec<(&str, &str)> = paths.iter().map(|path| (path.as_str(), "")).collect();
    let (hub, heard) = (Hub::holding(&files), Heard::default());
    let listed = answered(branch(&hub, "translations", &heard).paths());
    assert_eq!(listed.unwrap().unwrap(), paths);
}

#[test]
fn the_files_a_project_is_read_by_are_read_at_once() {
    let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
    let branch = branch(&hub, "translations", &heard);
    let read = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
        answered(branch.together(&paths)).unwrap()
    };
    let asked = [
        "lang/en.json",
        "lang/nl.json",
        "lang/de.json",
        ".reef/state/a",
    ];
    let held = Instead::from([
        ("lang/en.json".to_owned(), Some(b"{}".to_vec())),
        ("lang/nl.json".to_owned(), Some(b"old".to_vec())),
        ("lang/de.json".to_owned(), None),
        (".reef/state/a".to_owned(), None),
    ]);
    assert_eq!(read(&asked), held);
    // Where the branch is, its tree, and each of the two that are there.
    assert_eq!(hub.asked(), 4);
    // What was read once is at hand until it changes.
    assert_eq!(read(&asked), held);
    assert!(hub.asked() <= 6, "{}", hub.asked());
    // One that is no file's path is left out, and read by itself.
    assert_eq!(read(&["../a", "lang/de.json"]).len(), 1);
    // A directory is no file: each is then read by itself.
    assert_eq!(read(&["lang", "lang/en.json"]), Instead::new());
}

#[test]
fn a_branch_that_cannot_be_listed_is_no_project_without_files() {
    let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
    let gone = branch(&hub, "gone", &heard);
    assert_eq!(answered(gone.paths()).unwrap(), Err(Unlisted));
    hub.falls();
    let down = branch(&hub, "translations", &heard);
    assert_eq!(answered(down.paths()).unwrap(), Err(Unlisted));
    let said = heard.said();
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(
        said[0],
        "the branch could not be listed: it is not there, or the token does not reach it"
    );
    assert!(said[1].starts_with("the branch could not be listed: "));
    assert!(said[1].contains("503"), "{said:?}");
}

#[test]
fn an_edit_of_several_files_is_one_commit() {
    let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
    let branch = branch(&hub, "translations", &heard);
    let edit = [
        written("lang/nl.json", Some("old"), "new"),
        written(".reef/state/nl.jsonl", None, "record"),
    ];
    assert_eq!(answered(branch.commit(&edit, &By::Reef)).unwrap(), Ok(()));
    assert_eq!(hub.messages(), ["The first", "Update the translations"]);
    assert_eq!(hub.text("lang/nl.json").unwrap(), "new");
    assert_eq!(hub.text(".reef/state/nl.jsonl").unwrap(), "record");
    // One that writes nothing asks nothing.
    let asked = hub.asked();
    assert_eq!(answered(branch.commit(&[], &By::Reef)).unwrap(), Ok(()));
    assert_eq!(hub.asked(), asked);
}

#[test]
fn a_commit_names_who_edited_where_the_project_asks_for_it() {
    let people = "[editor]\nauth = [\"magic-link\"]\n\
                  [editor.people]\nada = { email = \"ada@example.test\" }\n";
    let asked = format!("[publish]\nauthor = \"person\"\n{people}");
    let edit = [
        written("lang/nl.json", Some("old"), "new"),
        written(".reef/state/nl/lang/nl.json.jsonl", None, "{}"),
    ];
    let person = |id: &str| By::Person(id.to_owned());
    let by_ada = person("ada");
    let named = |more: &str, by: &By| {
        let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
        let branch = branch_of(&hub, "translations", &heard, more);
        assert_eq!(answered(branch.commit(&edit, by)).unwrap(), Ok(()));
        hub.author()
    };
    let ada = serde_json::json!({ "name": "ada", "email": "ada@example.test" });
    assert_eq!(named(&asked, &by_ada), Some(ada));
    // An address is put in no history nobody asked to have it in.
    assert_eq!(named(people, &by_ada), None);
    // Nor is an engine anybody, or whoever was invited.
    for by in [By::Reef, person("invite-1")] {
        assert_eq!(named(&asked, &by), None, "{by:?}");
    }
}

#[test]
fn an_edit_of_what_changed_since_writes_nothing() {
    let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
    let branch = branch(&hub, "translations", &heard);
    let other = written("lang/en.json", Some("{}"), "new");
    for stale in [
        written("lang/nl.json", Some("older"), "new"),
        written("lang/nl.json", None, "new"),
        written("lang/de.json", Some("old"), "new"),
    ] {
        let path = stale.path.clone();
        let edit = [other.clone(), stale];
        assert_eq!(
            answered(branch.commit(&edit, &By::Reef)).unwrap(),
            changed(&path)
        );
    }
    // Another writes one of the files between the read of it and the commit.
    hub.racing("lang/nl.json", "another's");
    let edit = [other, written("lang/nl.json", Some("old"), "new")];
    assert_eq!(
        answered(branch.commit(&edit, &By::Reef)).unwrap(),
        changed("lang/nl.json")
    );
    assert_eq!(hub.messages(), ["The first", "Another's"]);
    assert_eq!(hub.text("lang/nl.json").unwrap(), "another's");
    assert_eq!(hub.text("lang/en.json").unwrap(), "{}");
    assert_eq!(heard.said(), Vec::<String>::new());
}

#[test]
fn an_edit_beside_another_s_of_other_files_is_committed_after_it() {
    let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
    let branch = branch(&hub, "translations", &heard);
    hub.racing("lang/en.json", "another's");
    let edit = [
        written("lang/nl.json", Some("old"), "new"),
        written("lang/nl.jsonl", None, "record"),
    ];
    assert_eq!(answered(branch.commit(&edit, &By::Reef)).unwrap(), Ok(()));
    assert_eq!(hub.text("lang/en.json").unwrap(), "another's");
    assert_eq!(hub.text("lang/nl.json").unwrap(), "new");
}

#[test]
fn an_edit_the_forge_does_not_take_says_why_to_the_log() {
    let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
    let branch = branch(&hub, "translations", &heard);
    let unwritten = |path: &str, commit| match commit {
        Err(Uncommitted::Unwritten { path: named, why }) => {
            assert_eq!(named, path);
            why
        }
        other => panic!("{other:?}"),
    };
    let outside = [written("../out.json", None, "x")];
    let why = unwritten(
        "../out.json",
        answered(branch.commit(&outside, &By::Reef)).unwrap(),
    );
    // A directory stands where the file would.
    let onto = [written("lang", None, "x")];
    let stood = unwritten("lang", answered(branch.commit(&onto, &By::Reef)).unwrap());
    let blocked = [written("lang/nl.json/a.json", None, "x")];
    let through = unwritten(
        "lang/nl.json/a.json",
        answered(branch.commit(&blocked, &By::Reef)).unwrap(),
    );
    let edit = [
        written("lang/nl.json", Some("old"), "new"),
        written("lang/nl.jsonl", None, "record"),
    ];
    hub.closes();
    let closed = unwritten(
        "lang/nl.json",
        answered(branch.commit(&edit, &By::Reef)).unwrap(),
    );
    hub.falls();
    let down = unwritten(
        "lang/nl.json",
        answered(branch.commit(&edit, &By::Reef)).unwrap(),
    );
    let said =
        [why, stood, through, closed, down].map(|why| format!("an edit was not committed: {why}"));
    assert_eq!(heard.said(), said);
    assert_eq!(hub.messages(), ["The first"]);
}

#[test]
fn it_shows_itself_without_the_token() {
    let (hub, heard) = (Hub::holding(&PATHS), Heard::default());
    let shown = format!("{:?}", branch(&hub, "translations", &heard));
    assert!(shown.starts_with("Branch { files: "), "{shown}");
    assert!(!shown.contains(TOKEN), "{shown}");
}

#[test]
fn a_file_left_with_nothing_in_it_is_taken_away() {
    let record = ".reef/state/nl/lang/nl.json.jsonl";
    let hub = Hub::holding(&[("lang/nl.json", "old"), (record, "a record")]);
    let branch = branch(&hub, "translations", &Heard::default());
    let files = [
        written("lang/nl.json", Some("old"), "new"),
        written(record, Some("a record"), ""),
        // One made with nothing in it is a file all the same.
        written("lang/de.json", None, ""),
    ];
    assert_eq!(answered(branch.commit(&files, &By::Reef)).unwrap(), Ok(()));
    assert_eq!(hub.text("lang/nl.json").as_deref(), Some("new"));
    assert_eq!(hub.text(record), None);
    assert_eq!(hub.text("lang/de.json").as_deref(), Some(""));
}
