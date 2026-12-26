//! A whole project translated, as `reef translate` does it: its catalogs read
//! through the files port, each message that needs a translation asked of
//! its route, and what came of it written back into its catalog, its sidecar
//! and the memory, touching nothing else.

use std::collections::BTreeSet;

use jiff::Timestamp;
use lunarlight_files::{Below, Files, FilesError, FilesErrorKind, Kept};
use lunarlight_testkit::{FakeClock, FakeFiles};
use reef_config::Proposer;
use reef_engines::project::{self, Asked, Came, Note, Translated, Unread, Written, appended};
use reef_engines::{Human, InMemory, Run};
use reef_model::{ContextLevel, Fingerprint, Message, State, Syntax};
use reef_workflow::{By, Sidecar, Standing};

use super::*;
use crate::chain::{Scripted, proposal};

const NOW: &str = "2026-12-22T10:00:00Z";

pub(crate) fn clock() -> FakeClock {
    FakeClock::at(NOW.parse().unwrap())
}

fn below(path: &str) -> Below {
    Below::new(path).unwrap()
}

/// A project of `files`, each a path and its text.
pub(crate) fn files(of: &[(&str, &str)]) -> FakeFiles {
    let files = FakeFiles::new();
    for (path, text) in of {
        put(&files, path, text.as_bytes());
    }
    files
}

fn put(files: &FakeFiles, path: &str, bytes: &[u8]) {
    now(files.write(&below(path), bytes.to_vec(), Kept::SHARED)).unwrap();
}

fn text(files: &FakeFiles, path: &str) -> Option<String> {
    let bytes = now(files.read(&below(path), 1 << 20)).unwrap();
    bytes.map(|bytes| String::from_utf8(bytes).unwrap())
}

pub(crate) fn read(more: &str) -> Config {
    let text = format!("[project]\nsource = \"en\"\nlocales = [\"de\", \"nl\"]\n{more}");
    reef_config::read("reef.toml", &text).unwrap_or_else(|errors| panic!("{errors}"))
}

/// What a plan of `files` by `config` read, and what `engines` made of it.
fn translate<E: Engine>(
    config: &Config,
    files: &FakeFiles,
    engines: &BTreeMap<String, E>,
    asked: &Asked,
) -> (Vec<Note>, Translated) {
    let paths = files.paths();
    let whole = project::Project {
        config,
        files,
        paths: &paths,
        code: None,
    };
    let plan = now(project::plan(&whole, asked, &redactor(), &clock())).unwrap();
    let notes = plan.notes().to_vec();
    let (human, cache) = (Human::default(), InMemory::default());
    let done = now(Run::new(engines, &human, &cache, config).translate(plan.jobs()));
    (notes, plan.finish(config, done, &clock()))
}

/// What came of each message, as `locale key: what`.
fn came(translated: &Translated) -> Vec<String> {
    translated
        .messages
        .iter()
        .map(|reported| {
            let came = match &reported.came {
                Came::Written {
                    engine,
                    state,
                    warnings,
                } => format!("{state} by {engine}, {} warned", warnings.len()),
                Came::Failed(problems) => {
                    let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
                    format!("failed: {}", problems.join("; "))
                }
                Came::Queued => "queued".to_owned(),
                Came::Stopped => "stopped".to_owned(),
                Came::Refused(why) => format!("refused: {why}"),
            };
            let errors: Vec<String> = reported
                .errors
                .iter()
                .map(|(engine, error)| format!(" [{engine}: {error}]"))
                .collect();
            format!(
                "{} {} {}: {came}{}",
                reported.path,
                reported.locale,
                reported.key,
                errors.concat()
            )
        })
        .collect()
}

fn paths(translated: &Translated) -> Vec<&str> {
    let files = translated.files.iter();
    files.map(|file| file.path.as_str()).collect()
}

fn after<'t>(translated: &'t Translated, path: &str) -> &'t str {
    let file = translated.files.iter().find(|file| file.path == path);
    std::str::from_utf8(&file.unwrap().after).unwrap()
}

const ENGLISH: &str = "<?php

return [
    'title' => 'Invoices',
    'paid' => 'Paid on :date',
    'token' => 'Debug token GITHUB',
    'save' => 'Save',
    'due' => 'Due :when',
];
";

const GERMAN: &str = "<?php

return [
    // Kept as it was.
    'title' => 'Rechnungen',
    'menu' => 'Menü',
];
";

const REMEMBERED: &str = r#"{"source":"Save","target":"Speichern","key":"app.save","origin":"human","state":"approved","at":"2026-12-01T00:00:00Z"}
"#;

const LARAVEL: &str = r#"
[[catalog]]
format = "laravel-php"
path = "lang/{locale}/*.php"
[context]
level = 1
[[engine]]
id = "libre"
kind = "libretranslate"
url = "http://localhost:5000"
secret = "LIBRE_KEY"
[route]
default = ["tm-exact", "libre"]
nl = "human"
"#;

fn laravel() -> FakeFiles {
    files(&[
        ("lang/en/app.php", &ENGLISH.replace("GITHUB", &github())),
        ("lang/de/app.php", GERMAN),
        (".reef/memory/en-de.jsonl", REMEMBERED),
    ])
}

#[test]
fn a_project_is_translated_and_only_what_changed_is_written() {
    let config = read(LARAVEL);
    let wire = Wire::new(include_str!("../cassettes/project.json"));
    let engines = engines(&config, &wire);
    let files = laravel();
    let (notes, translated) = translate(&config, &files, &engines, &Asked::default());
    wire.finish();
    assert_eq!(notes, []);
    let de = "lang/de/app.php de app";
    let nl = "lang/nl/app.php nl app";
    assert_eq!(
        came(&translated),
        [
            format!("{de}.paid: machine by libre, 0 warned"),
            format!(
                "{de}.token: failed:  [libre: the message had something redacted, so it was not sent]"
            ),
            format!("{de}.save: machine by tm-exact, 0 warned"),
            format!("{de}.due: failed: `:when` is missing (placeholders)"),
            format!("{nl}.title: queued"),
            format!("{nl}.paid: queued"),
            format!("{nl}.token: queued"),
            format!("{nl}.save: queued"),
            format!("{nl}.due: queued"),
        ]
    );
    let sidecar = ".reef/state/de/lang/de/app.php.jsonl";
    assert_eq!(
        paths(&translated),
        [".reef/memory/en-de.jsonl", sidecar, "lang/de/app.php"]
    );
    // The file keeps every byte it had, and takes the new messages in its
    // own style.
    assert_eq!(
        after(&translated, "lang/de/app.php"),
        "<?php

return [
    // Kept as it was.
    'title' => 'Rechnungen',
    'menu' => 'Menü',
    'paid' => 'Bezahlt am :date',
    'save' => 'Speichern',
];
"
    );
    // Each lands where an engine's translation does, and waits for review.
    let record = after(&translated, sidecar);
    let kept = Sidecar::parse(record).unwrap().kept();
    let standing = |key: &str| kept.standings.get(&Key::new(key)).cloned().unwrap();
    let at: Timestamp = NOW.parse().unwrap();
    let english = english_of(&ENGLISH.replace("GITHUB", &github()));
    let each = [
        ("app.paid", "libre", "Bezahlt am :date"),
        ("app.save", "tm-exact", "Speichern"),
    ];
    // The record keeps the text as its catalog reads back.
    for (key, engine, text) in each {
        let message = Message::new(Syntax::Plain, text);
        assert_eq!(
            standing(key),
            Standing {
                state: State::new("machine"),
                fingerprint: Some(english[key].clone()),
                by: Some(By::Engine(engine.to_owned())),
                author: None,
                text: Some(Fingerprint::of_message(&message)),
                at: Some(at),
            }
        );
    }
    assert_eq!(kept.standings.len(), 2);
    // The memory learns what the engine translated, and knew the rest.
    assert_eq!(
        after(&translated, ".reef/memory/en-de.jsonl"),
        format!(
            "{REMEMBERED}{}\n",
            r#"{"source":"Paid on :date","target":"Bezahlt am :date","key":"app.paid","origin":"engine:libre","state":"machine","at":"2026-12-22T10:00:00Z"}"#
        )
    );

    // Written, each file holds what it was to.
    assert_eq!(now(project::apply(&files, &translated.files)), []);
    for written in &translated.files {
        let bytes = String::from_utf8(written.after.clone()).unwrap();
        assert_eq!(text(&files, &written.path), Some(bytes));
    }
    assert_eq!(text(&files, "lang/nl/app.php"), None);
    // Written again, nothing is overwritten that is not what was read.
    let left = now(project::apply(&files, &translated.files));
    assert_eq!(left.len(), 3);
    for (_, why) in left {
        assert_eq!(
            why,
            "it changed since it was read, and is left as it is now"
        );
    }
}

/// The fingerprint of each message of the English catalog `text`.
fn english_of(text: &str) -> BTreeMap<String, Fingerprint> {
    let catalogs = files(&[("lang/en/app.php", text)]);
    let config = read(LARAVEL);
    let paths = catalogs.paths();
    let place = &reef_formats::places(&config.project, &config.project.catalogs[0], &paths)[0];
    let file = reef_formats::File {
        files: &config.project.catalogs[0],
        place,
        source: &config.project.source,
        text,
    };
    let format = reef_formats::format(FormatId::LaravelPhp).unwrap();
    let catalog = format.read(&file).unwrap().remove(0);
    catalog
        .entries
        .iter()
        .map(|entry| (entry.key.as_str().to_owned(), Fingerprint::of(entry)))
        .collect()
}

/// A run with one scripted engine, which answers `answers` in turn.
fn scripted(answers: &[&str]) -> BTreeMap<String, Scripted> {
    let answers = answers
        .iter()
        .map(|text| Ok(proposal("scripted", &[("", text)])))
        .collect();
    BTreeMap::from([("scripted".to_owned(), Scripted::new(Kind::Llm, answers))])
}

const SCRIPTED: &str = r#"
[[engine]]
id = "scripted"
kind = "llm"
provider = "anthropic"
model = "claude-sonnet-5-5"
secret = "ANTHROPIC_KEY"
[route]
default = "scripted"
"#;

#[test]
fn an_outdated_translation_is_translated_again_only_when_asked() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n"
    ));
    let old = Entry {
        key: Key::new("Invoices"),
        message: Message::new(Syntax::Plain, "Bills"),
        description: None,
        state: None,
        references: Vec::new(),
    };
    let reviewed = Standing {
        state: State::new("reviewed"),
        fingerprint: Some(Fingerprint::of(&old)),
        by: Some(By::Person("ana".to_owned())),
        author: None,
        text: None,
        at: Some("2026-12-01T00:00:00Z".parse().unwrap()),
    };
    let sidecar = ".reef/state/de/lang/de.json.jsonl";
    let line = reef_workflow::sidecar::encode(&Key::new("Invoices"), &reviewed);
    let project = files(&[
        ("lang/en.json", "{\"Invoices\": \"Invoices\"}\n"),
        ("lang/de.json", "{\"Invoices\": \"Rechnungen\"}\n"),
        (sidecar, &format!("{line}\n")),
    ]);
    let only_de = Asked {
        locales: vec![locale("de")],
        ..Asked::default()
    };
    let (_, translated) = translate(&config, &project, &scripted(&[]), &only_de);
    assert_eq!(translated, Translated::default());

    let outdated = Asked {
        outdated: true,
        ..only_de
    };
    let (_, translated) = translate(&config, &project, &scripted(&["Belege"]), &outdated);
    assert_eq!(
        came(&translated),
        ["lang/de.json de Invoices: machine by scripted, 0 warned"]
    );
    assert_eq!(
        after(&translated, "lang/de.json"),
        "{\"Invoices\": \"Belege\"}\n"
    );
    let kept = Sidecar::parse(after(&translated, sidecar)).unwrap().kept();
    let standing = &kept.standings[&Key::new("Invoices")];
    assert_eq!(standing.state, State::new("machine"));
    assert_eq!(standing.by, Some(By::Engine("scripted".to_owned())));
    // The memory learns it, in a file of its own where there was none.
    assert_eq!(
        paths(&translated),
        [".reef/memory/en-de.jsonl", sidecar, "lang/de.json"]
    );
}

#[test]
fn a_run_is_narrowed_to_the_languages_the_engine_and_the_level_asked_for() {
    let config = read(&format!(
        "{SCRIPTED}[context]\nlevel = 1\n  [context.locale.nl]\n  level = 2\n"
    ));
    let narrowed = Asked {
        locales: vec![locale("NL")],
        engine: Some("scripted".to_owned()),
        level: Some(ContextLevel::Code),
        outdated: false,
        messages: BTreeSet::new(),
    }
    .narrow(&config)
    .unwrap();
    assert_eq!(
        *narrowed.route.get(&locale("de")),
        [Proposer::Engine("scripted".to_owned())]
    );
    assert_eq!(
        *narrowed.context.levels.get(&locale("de")),
        ContextLevel::Code
    );
    assert_eq!(
        *narrowed.context.levels.get(&locale("nl")),
        ContextLevel::Code
    );
    for (engine, proposer) in [("tm-exact", Proposer::Memory), ("human", Proposer::Human)] {
        let asked = Asked {
            engine: Some(engine.to_owned()),
            ..Asked::default()
        };
        let narrowed = asked.narrow(&config).unwrap();
        assert_eq!(*narrowed.route.get(&locale("nl")), [proposer]);
    }
    assert_eq!(Asked::default().narrow(&config), Ok(config.clone()));
    let unknown = Asked {
        engine: Some("deepl".to_owned()),
        ..Asked::default()
    };
    assert_eq!(
        unknown.narrow(&config),
        Err(
            "reef.toml has no engine `deepl`; name the `id` of one of its `[[engine]]`s, \
             `tm-exact` or `human`"
                .to_owned()
        )
    );
    let elsewhere = Asked {
        locales: vec![locale("fr")],
        ..Asked::default()
    };
    assert_eq!(
        elsewhere.narrow(&config),
        Err(
            "`fr` is not a language the project is translated into; add it to `locales` \
             in reef.toml, or name one of them"
                .to_owned()
        )
    );
}

/// A project whose files cannot each be read.
fn passed_over() -> Config {
    read(&format!(
        "{SCRIPTED}
[[catalog]]
format = \"laravel-json\"
path = \"lang/{{locale}}.json\"
[[catalog]]
format = \"laravel-json\"
path = \"lang/{{locale}}.json\"
[[catalog]]
format = \"i18next\"
path = \"locales/{{locale}}/common.json\"
[[catalog]]
format = \"vue-i18n\"
path = \"web/{{locale}}.json\"
[[catalog]]
format = \"icu-json\"
path = \"bytes/{{locale}}.json\"
[[catalog]]
format = \"icu-json\"
path = \"gone/{{locale}}.json\"
[[catalog]]
format = \"icu-json\"
path = \"flat/*/{{locale}}.json\"
source = \"base/**/en.json\"
[[catalog]]
format = \"icu-json\"
path = \"twice/{{locale}}.json\"
"
    ))
}

#[test]
fn what_cannot_be_read_is_passed_over_and_named() {
    let config = passed_over();
    let twice = |state: &str| {
        let standing = Standing {
            state: State::new(state),
            fingerprint: None,
            by: None,
            author: None,
            text: None,
            at: None,
        };
        reef_workflow::sidecar::encode(&Key::new("a"), &standing)
    };
    let project = files(&[
        (
            "lang/en.json",
            "{\"Save\": \"Save\", \"Open\": \"Open\", \"Blank\": \"\"}\n",
        ),
        ("lang/de.json", "{\"Open\": \"Öffnen\"}\n"),
        (".reef/state/nl/lang/nl.json.jsonl", "not a record\n"),
        ("locales/en/common.json", "{\"save\": \"Save\"}\n"),
        ("locales/de/common.json", "{\"save\": "),
        ("web/en.json", "["),
        ("base/a/b/en.json", "{\"a\": \"A\"}\n"),
        ("twice/en.json", "{\"a\": \"A\"}\n"),
        ("twice/de.json", "{\"a\": \"A!\"}\n"),
        (
            ".reef/state/de/twice/de.json.jsonl",
            &format!("{}\n{}\n", twice("machine"), twice("reviewed")),
        ),
    ]);
    put(&project, "bytes/en.json", b"{\"a\": \"\xff\"}");
    put(&project, "locales/nl/common.json", b"\xff");
    let mut paths = project.paths();
    paths.push("gone/en.json".to_owned());
    let whole = project::Project {
        config: &config,
        files: &project,
        paths: &paths,
        code: None,
    };
    let plan = now(project::plan(
        &whole,
        &Asked::default(),
        &redactor(),
        &clock(),
    ))
    .unwrap();
    let asking: Vec<String> = plan
        .asking()
        .map(|asking| format!("{} {} {}", asking.path, asking.locale, asking.key))
        .collect();
    assert_eq!(asking, ["lang/de.json de Save", "twice/nl.json nl a"]);
    let notes: Vec<String> = plan
        .notes()
        .iter()
        .map(|note| format!("{}: {}", note.path, note.what))
        .collect();
    let sidecar = "line 1: this is not a record: expected ident; write the record as Reef does, \
                   or remove the line and run Reef again";
    assert_eq!(
        notes[..9],
        [
            format!(".reef/state/nl/lang/nl.json.jsonl: {sidecar}"),
            "locales/de/common.json: it cannot be read: line 1: a value was expected".to_owned(),
            "locales/nl/common.json: it is not UTF-8 text, which is all Reef writes".to_owned(),
            "web/en.json: it cannot be read: line 1: `{` was expected".to_owned(),
            "bytes/en.json: it is not UTF-8 text, which is all Reef writes".to_owned(),
            "gone/en.json: it is no longer there".to_owned(),
            "base/a/b/en.json: it has no place for `de` beside it".to_owned(),
            "base/a/b/en.json: it has no place for `nl` beside it".to_owned(),
            "twice/de.json: `a` was moved on two branches, to `machine` and `reviewed`; choose \
             where it stands; it is left as it is until then"
                .to_owned(),
        ]
    );
    assert_eq!(plan.notes().len(), 9);
}

#[test]
fn a_key_in_conflict_holds_back_only_itself() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n"
    ));
    let moved = |state: &str| {
        let standing = Standing {
            state: State::new(state),
            fingerprint: None,
            by: None,
            author: None,
            text: None,
            at: None,
        };
        reef_workflow::sidecar::encode(&Key::new("Save"), &standing)
    };
    let project = files(&[
        ("lang/en.json", "{\"Save\": \"Save\", \"Open\": \"Open\"}\n"),
        ("lang/de.json", "{\"Save\": \"Speichern\"}\n"),
        (
            ".reef/state/de/lang/de.json.jsonl",
            &format!("{}\n{}\n", moved("machine"), moved("reviewed")),
        ),
    ]);
    let paths = project.paths();
    let whole = project::Project {
        config: &config,
        files: &project,
        paths: &paths,
        code: None,
    };
    let asked = Asked {
        locales: vec![locale("de")],
        outdated: true,
        ..Asked::default()
    };
    let plan = now(project::plan(&whole, &asked, &redactor(), &clock())).unwrap();
    let asking: Vec<String> = plan
        .asking()
        .map(|asking| format!("{} {} {}", asking.path, asking.locale, asking.key))
        .collect();
    assert_eq!(asking, ["lang/de.json de Open"]);
    let notes: Vec<String> = plan
        .notes()
        .iter()
        .map(|note| format!("{}: {}", note.path, note.what))
        .collect();
    assert_eq!(
        notes,
        [
            "lang/de.json: `Save` was moved on two branches, to `machine` and `reviewed`; choose \
             where it stands; it is left as it is until then"
        ]
    );
}

#[test]
fn a_file_a_run_needs_and_cannot_read_stops_it() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n"
    ));
    let planned = |files: &FakeFiles| {
        let paths = files.paths();
        let whole = project::Project {
            config: &config,
            files,
            paths: &paths,
            code: None,
        };
        now(project::plan(
            &whole,
            &Asked::default(),
            &redactor(),
            &clock(),
        ))
        .map(|_| ())
    };
    let unread = |path: &str, what: &str| {
        Err(Unread {
            path: path.to_owned(),
            what: what.to_owned(),
        })
    };
    assert_eq!(planned(&files(&[])), Ok(()));
    let broken = files(&[(".reef/glossary.toml", "[[term]]\nsource = 1\n")]);
    assert!(
        planned(&broken)
            .unwrap_err()
            .to_string()
            .starts_with(".reef/glossary.toml: ")
    );
    let broken = files(&[(".reef/style/de.md", "+++\nformality = \"very\"\n+++\n")]);
    assert!(
        planned(&broken)
            .unwrap_err()
            .to_string()
            .starts_with(".reef/style/de.md: ")
    );
    let broken = files(&[(".reef/memory/en-nl.jsonl", "{}\n")]);
    assert!(
        planned(&broken)
            .unwrap_err()
            .to_string()
            .starts_with(".reef/memory/en-nl.jsonl: ")
    );
    let broken = FakeFiles::new();
    put(&broken, ".reef/glossary.toml", b"\xff");
    assert_eq!(
        planned(&broken),
        unread(".reef/glossary.toml", "it is not UTF-8 text")
    );
    let broken = FakeFiles::new();
    broken.fail_next(FilesError::new(
        FilesErrorKind::Refused,
        &below(".reef/glossary.toml"),
        "Permission denied",
    ));
    let refused = planned(&broken).unwrap_err();
    assert!(refused.what.starts_with("it cannot be read: "), "{refused}");
}

#[test]
fn a_written_file_shows_its_lengths_and_a_line_is_added_on_a_line_of_its_own() {
    let written = appended("a.jsonl", Some(b"{}".to_vec()), "{\"b\":1}\n");
    assert_eq!(written.after, b"{}\n{\"b\":1}\n");
    assert_eq!(
        format!("{written:?}"),
        "Written { path: \"a.jsonl\", before: Some(2), after: 11 }"
    );
    let fresh = appended("a.jsonl", None, "{}\n");
    assert_eq!(
        fresh,
        Written {
            path: "a.jsonl".to_owned(),
            before: None,
            after: b"{}\n".to_vec(),
        }
    );
}

#[test]
fn a_file_that_cannot_be_written_is_named() {
    let project = files(&[("a.json", "{}")]);
    let written = [Written {
        path: "a.json".to_owned(),
        before: Some(b"{}".to_vec()),
        after: b"{\"a\": 1}".to_vec(),
    }];
    let refused = FilesError::new(
        FilesErrorKind::Refused,
        &below("a.json"),
        "Permission denied",
    );
    project.fail_next(refused.clone());
    let left = now(project::apply(&project, &written));
    assert_eq!(left[0].1, format!("it cannot be read: {refused}"));
    // The read passes, and the write fails.
    let failing = FailingWrites(project);
    let left = now(project::apply(&failing, &written));
    assert!(left[0].1.starts_with("it cannot be written: "), "{left:?}");
}

/// Files that read as their fake does, and refuse every write.
struct FailingWrites(FakeFiles);

impl Files for FailingWrites {
    fn read(
        &self,
        path: &Below,
        most: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, FilesError>> + Send {
        self.0.read(path, most)
    }

    fn write(
        &self,
        path: &Below,
        _contents: Vec<u8>,
        _kept: Kept,
    ) -> impl Future<Output = Result<(), FilesError>> + Send {
        let refused = FilesError::new(FilesErrorKind::Refused, path, "Read-only file system");
        std::future::ready(Err(refused))
    }

    fn remove(&self, path: &Below) -> impl Future<Output = Result<bool, FilesError>> + Send {
        self.0.remove(path)
    }
}

/// What a run of `config` over `of`, answered `answers` by a scripted
/// engine, wrote, said of each message.
fn scripted_run(config: &Config, of: &[(&str, &str)], answers: &[&str]) -> Translated {
    let project = files(of);
    let (notes, translated) = translate(config, &project, &scripted(answers), &Asked::default());
    assert_eq!(notes, [], "{notes:?}");
    translated
}

const XLIFF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2">
    <file source-language="en" target-language="LANG" datatype="plaintext" original="app">
        <body>
UNITS        </body>
    </file>
</xliff>
"#;

fn xliff(language: &str, units: &str) -> String {
    XLIFF.replace("LANG", language).replace("UNITS", units)
}

#[test]
fn a_file_that_keeps_each_source_is_given_it_before_its_translation() {
    let mut config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"xliff\"\npath = \"xliff/{{locale}}.xlf\"\n"
    ));
    config.project.locales = vec![locale("de")];
    let unit = |id: &str, source: &str| {
        format!(
            "            <trans-unit id=\"{id}\">\n                <source>{source}</source>\n            </trans-unit>\n"
        )
    };
    let english = xliff(
        "en",
        &format!("{}{}", unit("a", "Open"), unit("b", "Close")),
    );
    let german = xliff("de", &unit("a", "Open"));
    let of = [
        ("xliff/en.xlf", english.as_str()),
        ("xliff/de.xlf", german.as_str()),
    ];
    let translated = scripted_run(&config, &of, &["Öffnen", "Schließen"]);
    assert_eq!(
        came(&translated),
        [
            "xliff/de.xlf de a: machine by scripted, 0 warned",
            "xliff/de.xlf de b: machine by scripted, 0 warned",
        ]
    );
    let written = after(&translated, "xliff/de.xlf");
    // Each target, the one already there too, stands in the state the run
    // gave it.
    let target = |id: &str, source: &str, text: &str| {
        format!(
            "            <trans-unit id=\"{id}\">\n                <source>{source}</source>\n                <target state=\"translated\">{text}</target>\n            </trans-unit>\n"
        )
    };
    let wanted = xliff(
        "de",
        &format!(
            "{}{}",
            target("a", "Open", "Öffnen"),
            target("b", "Close", "Schließen")
        ),
    );
    assert_eq!(written, wanted);
}

#[test]
fn an_outdated_target_is_written_in_the_state_the_run_gave_it() {
    let mut config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"xliff\"\npath = \"xliff/{{locale}}.xlf\"\n"
    ));
    config.project.locales = vec![locale("de")];
    let unit = |source: &str, target: &str| {
        format!(
            "            <trans-unit id=\"a\">\n                <source>{source}</source>\n{target}            </trans-unit>\n"
        )
    };
    let old = Entry {
        key: Key::new("a"),
        message: Message::new(Syntax::Plain, "Shut"),
        description: None,
        state: None,
        references: Vec::new(),
    };
    let reviewed = Standing {
        state: State::new("reviewed"),
        fingerprint: Some(Fingerprint::of(&old)),
        by: Some(By::Person("ana".to_owned())),
        author: None,
        text: None,
        at: Some("2026-12-01T00:00:00Z".parse().unwrap()),
    };
    let sidecar = ".reef/state/de/xliff/de.xlf.jsonl";
    let line = reef_workflow::sidecar::encode(&Key::new("a"), &reviewed);
    let english = xliff("en", &unit("Close", ""));
    let german = xliff(
        "de",
        &unit(
            "Close",
            "                <target state=\"signed-off\">Zu</target>\n",
        ),
    );
    let project = files(&[
        ("xliff/en.xlf", english.as_str()),
        ("xliff/de.xlf", german.as_str()),
        (sidecar, &format!("{line}\n")),
    ]);
    let outdated = Asked {
        outdated: true,
        ..Asked::default()
    };
    let (_, translated) = translate(&config, &project, &scripted(&["Schließen"]), &outdated);
    assert_eq!(
        came(&translated),
        ["xliff/de.xlf de a: machine by scripted, 0 warned"]
    );
    // The target it had was signed off; the one written is not, whatever the
    // file said of it before.
    let wanted = xliff(
        "de",
        &unit(
            "Close",
            "                <target state=\"translated\">Schließen</target>\n",
        ),
    );
    assert_eq!(after(&translated, "xliff/de.xlf"), wanted);
}

#[test]
fn a_file_of_every_language_is_given_a_language_it_did_not_have() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"xcstrings\"\npath = \"App/Localizable.xcstrings\"\n"
    ));
    let strings = r#"{
  "sourceLanguage" : "en",
  "strings" : {
    "Open" : {
      "localizations" : {
        "en" : {
          "stringUnit" : {
            "state" : "translated",
            "value" : "Open"
          }
        }
      }
    }
  },
  "version" : "1.0"
}
"#;
    let of = [("App/Localizable.xcstrings", strings)];
    let translated = scripted_run(&config, &of, &["Öffnen", "Openen"]);
    assert_eq!(
        came(&translated),
        [
            "App/Localizable.xcstrings de Open: machine by scripted, 0 warned",
            "App/Localizable.xcstrings nl Open: machine by scripted, 0 warned",
        ]
    );
    let written = after(&translated, "App/Localizable.xcstrings");
    assert!(
        written.contains("Öffnen") && written.contains("Openen"),
        "{written}"
    );
}

/// A project of the App Store's listing in `en-US`, translated into
/// `de-DE`, with `more` in its `reef.toml`.
fn listing(more: &str) -> Config {
    let text = format!(
        "[project]\nsource = \"en-US\"\nlocales = [\"de-DE\"]\n{SCRIPTED}\
         [[catalog]]\nformat = \"fastlane\"\npath = \"fastlane/metadata/{{locale}}/*.txt\"\n{more}"
    );
    reef_config::read("reef.toml", &text).unwrap_or_else(|errors| panic!("{errors}"))
}

#[test]
fn a_store_listing_is_held_to_the_bytes_its_store_counts() {
    let of = [
        ("fastlane/metadata/en-US/keywords.txt", "cheap,fast\n"),
        ("fastlane/metadata/en-US/name.txt", "App\n"),
    ];
    // Sixty characters, and a hundred and twenty bytes: more than the
    // hundred the App Store takes for its keywords.
    let keywords = "ä".repeat(60);
    let answers = [keywords.as_str(), "Name\n"];
    let translated = scripted_run(&listing("[checks]\nlength = \"error\"\n"), &of, &answers);
    let said = came(&translated);
    assert!(
        said[0].starts_with("fastlane/metadata/de-DE/keywords.txt de-DE keywords: failed: "),
        "{said:?}"
    );
    assert!(said[0].contains("120 bytes"), "{said:?}");
    // A field ends at its last word, which a file of one cannot take.
    assert!(
        said[1].starts_with(
            "fastlane/metadata/de-DE/name.txt de-DE name: refused: its file cannot take it"
        ),
        "{said:?}"
    );
    assert_eq!(translated.files, []);

    let translated = scripted_run(&listing(""), &of, &[&keywords, "Name"]);
    assert_eq!(
        came(&translated),
        [
            "fastlane/metadata/de-DE/keywords.txt de-DE keywords: machine by scripted, 1 warned",
            "fastlane/metadata/de-DE/name.txt de-DE name: machine by scripted, 0 warned",
        ]
    );
}

#[test]
fn what_the_workflow_does_not_take_is_refused() {
    let mut config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n"
    ));
    config.workflow.default.machine = None;
    let of = [("lang/en.json", "{\"Open\": \"Open\"}\n")];
    let only_de = Asked {
        locales: vec![locale("de")],
        ..Asked::default()
    };
    let project = files(&of);
    let (_, translated) = translate(&config, &project, &scripted(&["Öffnen"]), &only_de);
    let said = came(&translated);
    assert!(
        said[0].starts_with("lang/de.json de Open: refused: "),
        "{said:?}"
    );
    assert_eq!(translated.files, []);
}

#[test]
fn a_run_stops_asking_where_its_budget_is_spent() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n\
         [context]\nbudget = {{ tokens = 1 }}\n"
    ));
    let of = [
        ("lang/en.json", "{\"Open\": \"Open\"}\n"),
        (".reef/style/de.md", "Use the formal Sie.\n"),
    ];
    let translated = scripted_run(&config, &of, &[]);
    assert_eq!(
        came(&translated),
        [
            "lang/de.json de Open: stopped",
            "lang/nl.json nl Open: stopped"
        ]
    );
}

#[test]
fn a_run_asked_for_messages_translates_those_alone_again() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n"
    ));
    // Neither has a record: each waits as an engine's would.
    let project = files(&[
        (
            "lang/en.json",
            "{\"Invoices\": \"Invoices\", \"Paid\": \"Paid\"}\n",
        ),
        ("lang/de.json", "{\"Invoices\": \"Rechnungen\"}\n"),
    ]);
    let asked = Asked {
        locales: vec![locale("de")],
        messages: BTreeSet::from([("lang/de.json".to_owned(), Key::new("Invoices"))]),
        ..Asked::default()
    };
    let (_, translated) = translate(&config, &project, &scripted(&["Belege"]), &asked);
    assert_eq!(
        came(&translated),
        ["lang/de.json de Invoices: machine by scripted, 0 warned"]
    );
    assert_eq!(
        after(&translated, "lang/de.json"),
        "{\"Invoices\": \"Belege\"}\n"
    );
}
