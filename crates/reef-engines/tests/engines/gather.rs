//! A project gathered for its checks, as `reef check` reads it: each source
//! catalog with what is beside it in each language, what has changed in its
//! source since, and how long each message may be, read without the memory
//! that only a translation asks of.

use reef_engines::project::{self, Asked, Instead};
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
[[catalog]]
format = \"vue-i18n\"
path = \"web/{locale}.json\"
";

/// A record that `key` stands at `state`, with no fingerprint.
fn standing(key: &str, state: &str) -> String {
    let standing = Standing {
        state: State::new(state),
        fingerprint: None,
        by: None,
        author: None,
        text: None,
        at: None,
    };
    reef_workflow::sidecar::encode(&Key::new(key), &standing)
}

/// A record that `Invoices` was reviewed when its source said `Bills`, and
/// one that two branches moved `Save` apart.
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
        author: None,
        text: None,
        at: Some("2026-12-01T00:00:00Z".parse().unwrap()),
    };
    format!(
        "{}\n{}\n{}\n",
        reef_workflow::sidecar::encode(&Key::new("Invoices"), &standing),
        self::standing("Save", "machine"),
        self::standing("Save", "reviewed"),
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
            "{\"Invoices\": \"Rechnungen\", \"Save\": \"Speichern\", \"Gone\": \"Weg\"}\n",
        ),
        (".reef/state/de/lang/de.json.jsonl", reviewed.as_str()),
        ("lang/nl.json", "{\"Invoices\": \"Facturen :n\"}\n"),
        (".reef/state/nl/lang/nl.json.jsonl", "not a record\n"),
        ("web/en.json", "["),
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
    // as a copy of its source; one whose record does not read is held to
    // the gate as it is, without what is outdated in it.
    assert_eq!(
        targets(&project),
        [
            "lang/en.json: lang/de.json in de: Invoices,Save,Gone; Invoices; ",
            "lang/en.json: lang/nl.json in nl: Invoices; ; ",
            "docs/en/guide.md: docs/de/guide.md in de: ; ; ",
            "docs/en/guide.md: docs/nl/guide.md in nl: ; ; ",
        ]
    );
    let notes = |notes: &[reef_checks::Note]| -> Vec<String> {
        let notes = notes.iter();
        notes
            .map(|note| format!("{}: {}", note.path, note.what))
            .collect()
    };
    assert_eq!(
        notes(&project.passed),
        ["web/en.json: it cannot be read: line 1: `{` was expected"]
    );
    assert_eq!(
        notes(&project.unkept),
        [
            ".reef/state/nl/lang/nl.json.jsonl: line 1: this is not a record: expected ident; write \
          the record as Reef does, or remove the line and run Reef again"
        ]
    );
    assert_eq!(
        notes(&project.conflicts),
        [
            "lang/de.json: `Save` was moved on two branches, to `machine` and `reviewed`; choose \
          where it stands"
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
        [
            "lang/en.json: lang/nl.json in nl: Invoices; ; ",
            "docs/en/guide.md: docs/nl/guide.md in nl: ; ; ",
        ]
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

#[test]
fn a_key_with_no_text_in_its_source_is_said_to_be_in_no_conflict() {
    let config = read("[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n");
    let moved = |key: &str| {
        format!(
            "{}\n{}\n",
            standing(key, "machine"),
            standing(key, "reviewed")
        )
    };
    let sidecar = format!("{}{}", moved("Blank"), moved("Save"));
    let of = [
        ("lang/en.json", "{\"Blank\": \"\", \"Save\": \"Save\"}\n"),
        (
            "lang/de.json",
            "{\"Blank\": \"Nichts\", \"Save\": \"Speichern\"}\n",
        ),
        (".reef/state/de/lang/de.json.jsonl", sidecar.as_str()),
    ];
    // A key whose source says nothing is not translated, so it waits for
    // no choice.
    let project = gathered(&config, &of, &Asked::default());
    let conflicts: Vec<String> = project
        .conflicts
        .iter()
        .map(|note| format!("{}: {}", note.path, note.what))
        .collect();
    assert_eq!(
        conflicts,
        [
            "lang/de.json: `Save` was moved on two branches, to `machine` and `reviewed`; choose \
          where it stands"
        ]
    );
}

#[test]
fn a_survey_says_where_each_translation_of_each_target_stands() {
    let config = read(CATALOGS);
    let reviewed = reviewed();
    let files = self::files(&[
        (
            "lang/en.json",
            "{\"Invoices\": \"Invoices\", \"Save\": \"Save\"}\n",
        ),
        (
            "lang/de.json",
            "{\"Invoices\": \"Rechnungen\", \"Save\": \"Speichern\"}\n",
        ),
        (".reef/state/de/lang/de.json.jsonl", reviewed.as_str()),
        ("lang/nl.json", "{\"Invoices\": \"Facturen\"}\n"),
        (".reef/state/nl/lang/nl.json.jsonl", "not a record\n"),
    ]);
    let paths = files.paths();
    let whole = project::Project {
        config: &config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let survey = now(project::survey(&whole, &Asked::default(), &clock())).unwrap();
    assert_eq!(
        survey.project,
        now(project::gather(&whole, &Asked::default(), &clock())).unwrap()
    );
    let standings: Vec<Option<Vec<String>>> = survey
        .standings
        .iter()
        .map(|standings| {
            let standings = standings.as_ref()?.iter();
            let said = standings.map(|(key, standing)| format!("{key}: {}", standing.state));
            Some(said.collect())
        })
        .collect();
    // `Save` is in conflict, and the Dutch record does not read.
    assert_eq!(
        standings,
        [Some(vec!["Invoices: outdated".to_owned()]), None]
    );
    let conflicts: Vec<Vec<String>> = survey
        .conflicts
        .iter()
        .map(|conflicts| conflicts.iter().map(|one| one.key().to_string()).collect())
        .collect();
    assert_eq!(conflicts, [vec!["Save".to_owned()], Vec::new()]);
}

#[test]
fn the_source_alone_is_read_without_a_translation_or_what_stands_in_one() {
    let config = read(CATALOGS);
    let files = files(&[
        ("lang/en.json", "{\"Save\": \"Save\"}\n"),
        ("lang/de.json", "no JSON"),
        ("web/en.json", "{"),
        (".reef/glossary.toml", "[[term]]\nsource = \"Save\"\n"),
    ]);
    let paths = files.paths();
    let whole = project::Project {
        config: &config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let survey = now(project::sources(&whole, &Instead::new(), &clock())).unwrap();
    let project = &survey.project;
    let sources: Vec<&str> = project.sources.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(sources, ["lang/en.json"]);
    assert_eq!((project.targets.len(), survey.standings.len()), (0, 0));
    assert!(project.glossary.is_some());
    // Only what is wrong with the source is said.
    let passed: Vec<&str> = project.passed.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(passed, ["web/en.json"]);
}

#[test]
fn what_has_no_source_is_said_by_a_check_and_by_a_run() {
    let config = read(CATALOGS);
    let of = [
        ("lang/en.json", "{}\n"),
        ("docs/en/guide.md", "# Guide\n"),
        ("docs/de/guide.md", "# Handbuch\n"),
        ("web/de.json", "{}\n"),
        ("web/nl.json", "{}\n"),
    ];
    let project = gathered(&config, &of, &Asked::default());
    let [sourceless] = project.unsourced.catalogs.as_slice() else {
        panic!("{:?}", project.unsourced);
    };
    assert_eq!(sourceless.catalog, 2);
    assert_eq!(sourceless.files, ["web/de.json", "web/nl.json"]);
    assert_eq!(project.passed, []);

    let files = self::files(&of);
    let paths = files.paths();
    let whole = project::Project {
        config: &config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let every = Asked::default();
    let plan = now(project::plan(&whole, &every, &redactor(), &clock())).unwrap();
    let notes = plan.notes();
    assert_eq!(
        notes,
        [project::Note {
            path: "reef.toml".to_owned(),
            what: "line 13: `web/{locale}.json` leads to no file in `en`, the source language; \
                   translated without one: `web/de.json`, `web/nl.json`"
                .to_owned(),
        }]
    );

    // A translated file without its source is one of a language that is asked
    // for, or of none.
    let config = read("[[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{locale}/*.php\"\n");
    let of = [
        ("lang/en/app.php", "<?php return [];"),
        ("lang/de/old.php", "<?php return [];"),
        ("lang/nl/old.php", "<?php return [];"),
    ];
    let strays = |asked: &Asked| {
        let project = gathered(&config, &of, asked);
        let files = project.unsourced.files.into_keys();
        files.collect::<Vec<String>>()
    };
    assert_eq!(
        strays(&Asked::default()),
        ["lang/de/old.php", "lang/nl/old.php"]
    );
    let only_nl = Asked {
        locales: vec![locale("nl")],
        ..Asked::default()
    };
    assert_eq!(strays(&only_nl), ["lang/nl/old.php"]);
}
