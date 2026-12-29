use std::fs;
use std::path::PathBuf;

use reef_config::Config;
use reef_model::{Locale, Message, Syntax};
use reef_store::{Edit, Held, Sheets, Space};
use reef_workflow::Sheet;

use super::*;

const PROJECT: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"hybrid\"\n\
                       layer = \"container\"\n\n[[catalog]]\nformat = \"laravel-json\"\n\
                       path = \"lang/{locale}.json\"\n";

/// A project in an empty directory of one test, and the environment that
/// names its store.
fn project(test: &str, toml: &str) -> (PathBuf, Environment) {
    let root = std::env::temp_dir().join(format!("reef-sync-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("lang")).unwrap();
    fs::write(root.join("reef.toml"), toml).unwrap();
    fs::write(
        root.join("lang/en.json"),
        "{\n    \"a\": \"A\",\n    \"b\": \"B\"\n}\n",
    )
    .unwrap();
    fs::write(root.join("lang/nl.json"), "{\n    \"a\": \"Aap\"\n}\n").unwrap();
    let address = format!("sqlite:{}", root.join("reef.db").display());
    let vars = [("DATABASE_URL".to_owned(), address)];
    let environment = Environment {
        vars: vars.into_iter().collect(),
    };
    (root, environment)
}

/// Has the store hold `edits` of the Dutch sheet: each key, what it held and
/// what it holds now.
fn store(environment: &Environment, edits: &[(&str, Option<Held>, Option<Held>)]) {
    let config: Config = reef_config::read("reef.toml", PROJECT).unwrap();
    let stored = server::blocking(async {
        let (kv, space): (_, Space) = database::opened(&config, environment).await?;
        let sheet = Sheet {
            path: "lang/nl.json".to_owned(),
            locale: "nl".parse::<Locale>().unwrap(),
        };
        let edits = edits.iter().map(|(key, was, now)| Edit {
            key: Key::new(*key),
            was: was.clone(),
            now: now.clone(),
        });
        let edits: Vec<Edit> = edits.collect();
        let sheets = Sheets::new(&kv, space);
        sheets.write(&sheet, &edits).await.map_err(refused)
    });
    stored.unwrap();
}

fn held(text: &str) -> Held {
    Held {
        message: Message::new(Syntax::Plain, text),
        description: None,
    }
}

#[test]
fn a_sync_says_what_it_brings_and_what_waits() {
    let (root, environment) = project("report", PROJECT);
    let run = |arguments: &[&str]| sync(&root, arguments, &environment).unwrap();
    let brought = "lang/en.json (en)\n  to the store: `a`, `b`\nlang/nl.json (nl)\n  \
                   to the store: `a`\n\n";
    let count = "0 messages to the files, 3 to the store; 0 in conflict, 0 left as they are, 0 \
                 catalogs not synced.";
    let looked = run(&["--dry-run"]);
    assert_eq!(looked, (0, format!("{brought}Nothing is written: {count}")));
    let named = run(&["--config", "reef.toml"]);
    assert_eq!(named, (0, format!("{brought}{count}")));
    let nothing = count.replace('3', "0");
    assert_eq!(run(&[]), (0, nothing));

    // Changed on both sides, and one the file cannot hold.
    fs::write(root.join("lang/nl.json"), "{\n    \"a\": \"Kat\"\n}\n").unwrap();
    let described = Held {
        description: Some("A bear".to_owned()),
        ..held("Beer")
    };
    let edits = [
        ("a", Some(held("Aap")), Some(held("Hond"))),
        ("b", None, Some(described)),
    ];
    store(&environment, &edits);
    let (code, said) = run(&[]);
    assert_eq!(code, 1);
    assert_eq!(
        said,
        "lang/nl.json (nl)\n  in conflict: `a` says one thing in the file and another in the \
         store\n  left as it is: `b`: its file would not read back as the store has it\n\n0 \
         messages to the files, 0 to the store; 1 in conflict, 1 left as they are, 0 catalogs not \
         synced.\nWhat is in conflict waits in the conflict queue, as it is on both sides, until \
         somebody chooses."
    );
    fs::write(root.join("lang/nl.json"), "{").unwrap();
    let (code, said) = run(&["--dry-run"]);
    assert_eq!(code, 1);
    assert!(
        said.starts_with("lang/nl.json (nl) is not synced: it cannot be read: line 1"),
        "{said}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn many_keys_are_counted() {
    let keys: Vec<Key> = (0..12).map(|n| Key::new(n.to_string())).collect();
    assert_eq!(
        super::named(&keys),
        "`0`, `1`, `2`, `3`, `4`, `5`, `6`, `7`, `8`, `9` and 2 more"
    );
}

#[test]
fn what_it_cannot_sync_is_refused_with_why() {
    let said = |test: &str, toml: &str, arguments: &[&str], named: bool| {
        let (root, mut environment) = project(test, toml);
        if !named {
            environment.vars.clear();
        }
        let stopped = sync(&root, arguments, &environment).unwrap_err();
        fs::remove_dir_all(&root).unwrap();
        stopped.to_string()
    };
    let usage = said("usage", PROJECT, &["--now"], true);
    assert_eq!(
        usage,
        format!("`--now` is not an option of it\nusage: {USAGE}")
    );
    let files = said("files", &PROJECT.replace("hybrid", "files"), &[], true);
    assert!(files.contains("set `truth = \"hybrid\"`"), "{files}");
    let actions = said(
        "actions",
        &PROJECT.replace("container", "actions"),
        &[],
        true,
    );
    assert!(
        actions.contains("the `actions` layer has no store"),
        "{actions}"
    );
    let worker = said(
        "worker",
        &PROJECT.replace("container", "serverless"),
        &[],
        true,
    );
    assert!(worker.contains("which only a Worker reaches"), "{worker}");
    let unnamed = said("unnamed", PROJECT, &[], false);
    assert!(unnamed.contains("DATABASE_URL is missing"), "{unnamed}");
    let postgres = format!("{PROJECT}\n[store]\nbackend = \"postgres\"\n");
    let other = said("postgres", &postgres, &[], true);
    assert!(other.contains("name different stores"), "{other}");
}
