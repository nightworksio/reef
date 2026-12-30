use std::fs;
use std::path::PathBuf;

use super::*;

const PROJECT: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"store\"\n\
                       layer = \"container\"\n\n[[catalog]]\nformat = \"laravel-json\"\n\
                       path = \"lang/{locale}.json\"\n";

/// A project in an empty directory of one test, and the environment that
/// names its store.
fn project(test: &str, toml: &str) -> (PathBuf, Environment) {
    let root = std::env::temp_dir().join(format!("reef-import-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("lang")).unwrap();
    fs::write(root.join("reef.toml"), toml).unwrap();
    fs::write(root.join("lang/en.json"), "{\"a\": \"A\", \"b\": \"B\"}\n").unwrap();
    fs::write(root.join("lang/nl.json"), "{\"a\": \"Aap\"}\n").unwrap();
    let address = format!("sqlite:{}", root.join("reef.db").display());
    let environment = Environment {
        vars: [("DATABASE_URL".to_owned(), address)].into_iter().collect(),
    };
    (root, environment)
}

#[test]
fn an_import_says_what_it_brings_and_what_it_leaves() {
    let (root, environment) = project("report", PROJECT);
    let run = |arguments: &[&str]| import(&root, arguments, &environment).unwrap();
    assert_eq!(
        run(&["--config", "reef.toml"]),
        (
            0,
            "lang/en.json (en)\n  into the store: `a`, `b`\nlang/nl.json (nl)\n  into the store: \
             `a`\n\n3 messages into the store, 0 out of it; 0 left as the store has them, 0 in \
             conflict, 0 catalogs not imported."
                .to_owned()
        )
    );
    let nothing = "0 messages into the store, 0 out of it; 0 left as the store has them, 0 in \
                   conflict, 0 catalogs not imported.";
    assert_eq!(run(&[]), (0, nothing.to_owned()));

    fs::write(root.join("lang/en.json"), "{\"a\": \"A\", \"c\": \"C\"}\n").unwrap();
    fs::write(
        root.join("lang/nl.json"),
        "{\"a\": \"Kat\", \"c\": \"Cel\"}\n",
    )
    .unwrap();
    let state = root.join(".reef/state/nl/lang");
    fs::create_dir_all(&state).unwrap();
    let twice = "{\"key\":\"c\",\"state\":\"machine\"}\n{\"key\":\"c\",\"state\":\"reviewed\"}\n";
    fs::write(state.join("nl.json.jsonl"), twice).unwrap();
    assert_eq!(
        run(&[]),
        (
            1,
            "lang/en.json (en)\n  into the store: `c`\n  out of the store: `b`\nlang/nl.json (nl)\n  \
             left as the store has it: `a`\n  not imported: `c` was moved on two branches, to \
             `machine` and `reviewed`; choose where it stands\n\n1 message into the store, 1 out \
             of it; 1 left as the store has them, 1 in conflict, 0 catalogs not imported."
                .to_owned()
        )
    );
    fs::write(root.join("lang/nl.json"), "{").unwrap();
    let (code, said) = run(&[]);
    assert_eq!(code, 1);
    assert!(
        said.starts_with("lang/nl.json (nl) is not imported: it cannot be read: "),
        "{said}"
    );
    assert!(said.ends_with("1 catalog not imported."), "{said}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn an_import_is_into_the_store_of_store_truth_alone() {
    let stopped = |test: &str, toml: &str, arguments: &[&str]| {
        let (root, environment) = project(test, toml);
        let stopped = import(&root, arguments, &environment).unwrap_err();
        fs::remove_dir_all(&root).unwrap();
        stopped
    };
    let usage = stopped("usage", PROJECT, &["--now"]);
    assert_eq!(usage.code(), 2);
    let truth = |truth: &str| {
        let toml = PROJECT.replace("\"store\"", &format!("\"{truth}\""));
        stopped(truth, &toml, &[]).to_string()
    };
    assert!(truth("files").contains("there is no store to put them in"));
    assert!(truth("hybrid").starts_with("in `hybrid` truth `reef sync` puts"));
    let actions = PROJECT.replace("container", "actions");
    let actions = stopped("actions", &actions, &[]).to_string();
    assert!(
        actions.contains("the `actions` layer has no store"),
        "{actions}"
    );
}
