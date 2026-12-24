//! A project gathered for its checks, as `reef check` reads it: each source
//! catalog with what is beside it in each language, what has changed in its
//! source since, and how long each message may be, read without the memory
//! that only a translation asks of.

use reef_engines::project::{self, Asked};
use reef_model::{Fingerprint, State};
use reef_workflow::{By, Standing};

use super::*;
use crate::project::{clock, files, read};

/// What `config` gathers of `files`, asked for what `asked` asks.
fn gathered(config: &Config, files: &[(&str, &str)], asked: &Asked) -> reef_checks::Project {
    let files = self::files(files);
    let paths = files.paths();
    let whole = project::Project {
        config,
        files: &files,
        paths: &paths,
        code: None,
    };
    now(project::gather(&whole, asked, &clock())).unwrap()
}

/// Each target, as `source path: its path in its locale: keys; outdated keys;
/// limits`.
fn targets(project: &reef_checks::Project) -> Vec<String> {
    let keys =
        |keys: &mut dyn Iterator<Item = &Key>| keys.map(Key::as_str).collect::<Vec<_>>().join(",");
    project
        .targets
        .iter()
        .map(|target| {
            let source = &project.sources[target.source].path;
            let limits: Vec<String> = target
                .limits
                .iter()
                .map(|(key, limit)| format!("{key}={limit:?}"))
                .collect();
            format!(
                "{source}: {} in {}: {}; {}; {}",
                target.path,
                target.catalog.locale,
                keys(&mut target.catalog.entries.iter().map(|entry| &entry.key)),
                keys(&mut target.outdated.iter()),
                limits.join(",")
            )
        })
        .collect()
}

const CATALOGS: &str = "
[[catalog]]
format = \"laravel-json\"
path = \"lang/{locale}.json\"
[[catalog]]
format = \"markdown\"
path = \"docs/{locale}/guide.md\"
";

/// A record that `Invoices` was reviewed when its source said `Bills`.
fn reviewed() -> String {
    let old = Entry {
        key: Key::new("Invoices"),
        message: Message::new(Syntax::Plain, "Bills"),
        description: None,
        state: None,
        references: Vec::new(),
    };
    let standing = Standing {
        state: State::new("reviewed"),
        fingerprint: Some(Fingerprint::of(&old)),
        by: Some(By::Person("ana".to_owned())),
        at: Some("2026-12-01T00:00:00Z".parse().unwrap()),
    };
    format!(
        "{}\n",
        reef_workflow::sidecar::encode(&Key::new("Invoices"), &standing)
    )
}

#[test]
fn each_catalog_is_gathered_as_its_file_has_it_beside_its_source() {
    let config = read(CATALOGS);
    let reviewed = reviewed();
    let of = [
        (
            "lang/en.json",
            "{\"Invoices\": \"Invoices\", \"Save\": \"Save\"}\n",
        ),
        (
            "lang/de.json",
            "{\"Invoices\": \"Rechnungen\", \"Gone\": \"Weg\"}\n",
        ),
        (".reef/state/de/lang/de.json.jsonl", reviewed.as_str()),
        (".reef/state/nl/lang/nl.json.jsonl", "not a record\n"),
        ("docs/en/guide.md", "# Guide\n\nRead this.\n"),
        // A memory that does not read is no memory a check asks for.
        (".reef/memory/en-de.jsonl", "not a memory\n"),
        (
            ".reef/glossary.toml",
            "[[term]]\nsource = \"Invoices\"\nlocale.de = \"Rechnungen\"\n",
        ),
        (".reef/style/de.md", "+++\nformality = \"formal\"\n+++\n"),
    ];
    let project = gathered(&config, &of, &Asked::default());
    let sources: Vec<(&str, FormatId, usize)> = project
        .sources
        .iter()
        .map(|source| {
            (
                source.path.as_str(),
                source.format,
                source.catalog.entries.len(),
            )
        })
        .collect();
    assert_eq!(
        sources,
        [
            ("lang/en.json", FormatId::LaravelJson, 2),
            ("docs/en/guide.md", FormatId::Markdown, 2)
        ]
    );
    // A file that is not there yet has nothing translated, though it starts
    // as a copy of its source; one whose record does not read is passed
    // over, as a translation passes it over.
    assert_eq!(
        targets(&project),
        [
            "lang/en.json: lang/de.json in de: Invoices,Gone; Invoices; ",
            "docs/en/guide.md: docs/de/guide.md in de: ; ; ",
            "docs/en/guide.md: docs/nl/guide.md in nl: ; ; ",
        ]
    );
    let passed: Vec<String> = project
        .passed
        .iter()
        .map(|passed| format!("{}: {}", passed.path, passed.what))
        .collect();
    assert_eq!(
        passed,
        [
            ".reef/state/nl/lang/nl.json.jsonl: line 1: this is not a record: expected ident; write \
          the record as Reef does, or remove the line and run Reef again"
        ]
    );
    assert!(project.glossary.is_some());
    let styles: Vec<String> = project.styles.keys().map(ToString::to_string).collect();
    assert_eq!(styles, ["de"]);

    let only_nl = Asked {
        locales: vec![locale("nl")],
        ..Asked::default()
    };
    let project = gathered(&config, &of, &only_nl);
    assert_eq!(
        targets(&project),
        ["docs/en/guide.md: docs/nl/guide.md in nl: ; ; "]
    );
}

#[test]
fn a_message_of_a_listing_is_given_the_length_its_store_takes() {
    let text = "[project]\nsource = \"en-US\"\nlocales = [\"de-DE\"]\n\
                [[catalog]]\nformat = \"fastlane\"\npath = \"fastlane/metadata/{locale}/*.txt\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let of = [
        ("fastlane/metadata/en-US/keywords.txt", "cheap,fast\n"),
        ("fastlane/metadata/de-DE/keywords.txt", "billig,schnell\n"),
        ("fastlane/metadata/en-US/notes.txt", "Notes\n"),
    ];
    let project = gathered(&config, &of, &Asked::default());
    assert_eq!(
        targets(&project),
        [
            "fastlane/metadata/en-US/keywords.txt: fastlane/metadata/de-DE/keywords.txt in de-DE: \
             keywords; ; keywords=Limit { most: 100, counted: Bytes }",
            "fastlane/metadata/en-US/notes.txt: fastlane/metadata/de-DE/notes.txt in de-DE: ; ; ",
        ]
    );
}
