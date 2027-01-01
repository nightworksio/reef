use lunarlight_doctor::{ExitCodes, Status};
use reef_model::{Message, Syntax, Variant, When};

use super::*;
use crate::text::tests::locale;

mod library;

/// A `reef.toml` with `more` after its project.
pub(crate) fn config(more: &str) -> Config {
    let text = format!("[project]\nsource = \"en\"\nlocales = [\"nl\", \"de\"]\n{more}");
    reef_config::read("reef.toml", &text).unwrap()
}

pub(crate) fn entry(key: &str, message: Message) -> Entry {
    Entry {
        key: Key::new(key),
        message,
        description: None,
        state: None,
        references: Vec::new(),
    }
}

pub(crate) fn plain(key: &str, text: &str) -> Entry {
    entry(key, Message::new(Syntax::Plain, text))
}

pub(crate) fn catalog(path: &str, tag: &str, entries: Vec<Entry>) -> Catalog {
    Catalog {
        path: path.to_owned(),
        locale: locale(tag),
        namespace: None,
        entries,
    }
}

/// English, and its Dutch, of a Laravel app.
pub(crate) fn project() -> Project {
    let english = catalog(
        "lang/en/app.php",
        "en",
        vec![
            plain("app.hello", "Hello :name"),
            plain("app.pay", "Pay <b>now</b>"),
            plain("app.bye", "Goodbye"),
            plain("app.blank", ""),
            entry(
                "app.files",
                Message {
                    syntax: Syntax::Plain,
                    variants: vec![
                        Variant {
                            when: vec![When::Plural("one".to_owned())],
                            text: "One file".to_owned(),
                        },
                        Variant {
                            when: vec![When::Plural("other".to_owned())],
                            text: ":count files".to_owned(),
                        },
                    ],
                },
            ),
            plain("app.hello", "Hello again"),
        ],
    );
    let dutch = catalog(
        "lang/nl/app.php",
        "nl",
        vec![
            plain("app.hello", "Hallo :naam"),
            plain("app.pay", "Betaal <b>nu</b>"),
            plain("app.bye", ""),
            plain("app.blank", "Niets"),
            entry(
                "app.files",
                Message {
                    syntax: Syntax::Plain,
                    variants: vec![
                        Variant {
                            when: vec![When::Plural("one".to_owned())],
                            text: "Eén bestand".to_owned(),
                        },
                        Variant {
                            when: vec![When::Plural("other".to_owned())],
                            text: " ".to_owned(),
                        },
                    ],
                },
            ),
            plain("app.gone", "Weg"),
            plain("app.gone", "Weer weg"),
        ],
    );
    Project {
        sources: vec![Source {
            path: "lang/en/app.php".to_owned(),
            format: FormatId::LaravelPhp,
            kept: Vec::new(),
            faults: Vec::new(),
            libraries: BTreeMap::new(),
            catalog: english,
        }],
        targets: vec![
            Target {
                source: 0,
                path: "lang/nl/app.php".to_owned(),
                catalog: dutch,
                outdated: [Key::new("app.pay"), Key::new("app.bye")].into(),
                limits: BTreeMap::new(),
            },
            Target {
                source: 0,
                path: "lang/de/app.php".to_owned(),
                catalog: catalog("lang/de/app.php", "de", Vec::new()),
                outdated: BTreeSet::new(),
                limits: BTreeMap::new(),
            },
        ],
        glossary: None,
        styles: BTreeMap::new(),
        passed: vec![Note {
            path: "lang/fr/app.php".to_owned(),
            what: "it cannot be read: a `,` should be here".to_owned(),
        }],
        unkept: vec![Note {
            path: ".reef/state/de/lang/de/app.php.jsonl".to_owned(),
            what: "line 1: this is not a record".to_owned(),
        }],
        conflicts: vec![Note {
            path: "lang/nl/app.php".to_owned(),
            what: "`app.hello` was moved on two branches, to `machine` and `reviewed`; choose \
                   where it stands"
                .to_owned(),
        }],
        unsourced: Unsourced::default(),
    }
}

/// What each finding of `report` is, by its status, its check and what it
/// says, with where it is.
pub(crate) fn said(report: &Report) -> Vec<String> {
    report
        .checks()
        .iter()
        .map(|checked| {
            let finding = checked.finding();
            let at = finding
                .location()
                .map_or_else(String::new, |at| format!(" at {}", at.file()));
            format!(
                "{} {}: {}{at}",
                finding.status().as_str(),
                checked.id(),
                finding.what()
            )
        })
        .collect()
}

fn used(keys: &[&str]) -> Usages {
    Usages::Scanned(Used {
        keys: keys.iter().map(|key| Key::new(*key)).collect(),
        passed: BTreeMap::new(),
        handed: BTreeSet::new(),
        unknown: Vec::new(),
        hardcoded: Vec::new(),
    })
}

#[test]
fn the_code_is_read_where_its_keys_are_checked_and_a_framework_says_how_it_asks() {
    let unread = |more: &str| match Usages::unread(&config(more)) {
        Some(Usages::Unscanned(why)) => why,
        other => format!("{other:?}"),
    };
    assert_eq!(unread(""), "None");
    for one in ["unused = \"off\"", "unknown = \"off\""] {
        for more in ["", "hardcoded = \"off\"\n"] {
            assert_eq!(unread(&format!("[checks]\n{one}\n{more}")), "None");
        }
    }
    let perhaps = "unused = \"off\"\nunknown = { default = \"off\", unsure = \"warn\" }";
    assert_eq!(
        unread(&format!("[checks]\n{perhaps}\nhardcoded = \"off\"\n")),
        "None"
    );
    assert_eq!(
        unread("[checks]\nunused = \"off\"\nunknown = \"off\"\nhardcoded = \"off\"\n"),
        "`unused`, `unknown` and `hardcoded` are off"
    );
    let text = "[checks]\nunused = \"off\"\nunknown = \"off\"\n";
    assert_eq!(unread(text), "None");
    assert_eq!(
        unread(&format!(
            "{text}[scan]\nhardcoded = {{ enabled = false }}\n"
        )),
        "`unused`, `unknown` and `hardcoded` are off"
    );
    let why = unread("[scan]\nframeworks = []\n");
    assert!(why.starts_with("no framework is named"), "{why}");
}

#[test]
fn a_project_is_held_to_every_check_in_each_language() {
    let report = check(&project(), &config(""), &used(&["app.hello", "app.files"]));
    assert_eq!(
        said(&report),
        [
            "fail read: passed over: it cannot be read: a `,` should be here at lang/fr/app.php",
            "fail state: line 1: this is not a record at .reef/state/de/lang/de/app.php.jsonl",
            "warn conflict: `app.hello` was moved on two branches, to `machine` and `reviewed`; \
             choose where it stands at lang/nl/app.php",
            "warn missing: 4 not translated into de: `app.hello`, `app.pay`, `app.bye`, `app.files` \
             at lang/de/app.php",
            "warn missing: 1 not translated into nl: `app.bye` at lang/nl/app.php",
            "warn missing: `app.files` in nl [other]: the text is empty at lang/nl/app.php",
            "warn unused: 2 used by no code: `app.pay`, `app.bye` at lang/en/app.php",
            "warn orphans: 1 in nl and not in the source: `app.gone` at lang/nl/app.php",
            "warn outdated: 1 in nl whose source changed since: `app.pay` at lang/nl/app.php",
            "fail placeholders: `app.hello` in nl: `:name` is missing at lang/nl/app.php",
            "fail placeholders: `app.hello` in nl: `:naam` is no placeholder of the message \
             at lang/nl/app.php",
            "ok checked: 4 messages in 1 catalogs of the source language, held to 2 languages",
        ]
    );
    assert_eq!(
        (
            report.count(Status::Fail),
            report.count(Status::Warn),
            report.exit_code(ExitCodes::FAILURES)
        ),
        (4, 7, 1)
    );
}

#[test]
fn each_check_is_as_serious_as_checks_makes_it_in_each_language() {
    let config = config(
        "[checks]\nmissing = { default = \"error\", locale = { de = \"off\" } }\n\
         placeholders = \"warn\"\nunused = \"off\"\nunknown = \"off\"\norphans = \"off\"\noutdated = \"error\"\n\
         hardcoded = \"off\"\n",
    );
    let report = check(&project(), &config, &used(&[]));
    assert_eq!(
        said(&report),
        [
            "fail read: passed over: it cannot be read: a `,` should be here at lang/fr/app.php",
            "fail state: line 1: this is not a record at .reef/state/de/lang/de/app.php.jsonl",
            "warn conflict: `app.hello` was moved on two branches, to `machine` and `reviewed`; \
             choose where it stands at lang/nl/app.php",
            "fail missing: 1 not translated into nl: `app.bye` at lang/nl/app.php",
            "fail missing: `app.files` in nl [other]: the text is empty at lang/nl/app.php",
            "fail outdated: 1 in nl whose source changed since: `app.pay` at lang/nl/app.php",
            "warn placeholders: `app.hello` in nl: `:name` is missing at lang/nl/app.php",
            "warn placeholders: `app.hello` in nl: `:naam` is no placeholder of the message \
             at lang/nl/app.php",
            "ok checked: 4 messages in 1 catalogs of the source language, held to 2 languages",
        ]
    );
    // What is off in a language is not reported in it.
    let lenient = config_off_in_nl();
    let report = check(
        &project(),
        &lenient,
        &used(&["app.hello", "app.pay", "app.bye", "app.files"]),
    );
    let missing: Vec<String> = said(&report)
        .into_iter()
        .filter(|said| said.contains(" missing: "))
        .collect();
    assert_eq!(
        missing,
        [
            "warn missing: 4 not translated into de: `app.hello`, `app.pay`, `app.bye`, `app.files` \
          at lang/de/app.php"
        ]
    );
}

fn config_off_in_nl() -> Config {
    config("[checks]\nmissing = { locale = { nl = \"off\" } }\n")
}

#[test]
fn a_check_that_cannot_run_says_why() {
    let report = check(
        &Project::default(),
        &config("[scan]\nhardcoded = { enabled = false }\n"),
        &Usages::Unscanned("nothing says how the code asks for a key".to_owned()),
    );
    assert_eq!(
        said(&report),
        [
            "skip unused: nothing says how the code asks for a key",
            "skip unknown: nothing says how the code asks for a key",
            "warn checked: 0 messages in 0 catalogs of the source language, held to 0 languages",
        ]
    );
    let report = check(
        &Project::default(),
        &config("[checks]\nunused = \"off\"\nunknown = \"off\"\n"),
        &Usages::Unscanned("nothing names a framework".to_owned()),
    );
    assert_eq!(
        said(&report).first().map(String::as_str),
        Some("skip hardcoded: nothing names a framework")
    );
    let quiet = check(
        &Project::default(),
        &config("[checks]\nunused = \"off\"\nunknown = \"off\"\nhardcoded = \"off\"\n"),
        &Usages::Unscanned("unread".to_owned()),
    );
    assert_eq!(said(&quiet).len(), 1);
}

#[test]
fn a_source_text_that_does_not_read_fails_the_syntax_in_its_own_language() {
    let english = catalog(
        "messages/en.json",
        "en",
        vec![
            entry(
                "broken",
                Message::new(Syntax::Icu, "{count, plural, one {#}"),
            ),
            entry(
                "fine",
                Message::new(Syntax::Icu, "{count, plural, one {#} other {#}}"),
            ),
            // Only its syntax: English has no `few`, and that is a plural's.
            entry(
                "odd",
                Message::new(Syntax::Icu, "{n, plural, few {#} other {#}}"),
            ),
        ],
    );
    let project = Project {
        sources: vec![Source {
            path: "messages/en.json".to_owned(),
            format: FormatId::IcuJson,
            kept: Vec::new(),
            faults: Vec::new(),
            libraries: BTreeMap::new(),
            catalog: english,
        }],
        // A target whose source is not there is passed over.
        targets: vec![Target {
            source: 1,
            path: "messages/nl.json".to_owned(),
            catalog: catalog("messages/nl.json", "nl", Vec::new()),
            outdated: BTreeSet::new(),
            limits: BTreeMap::new(),
        }],
        ..Project::default()
    };
    let report = check(
        &project,
        &config("[checks]\nhardcoded = \"off\"\n"),
        &used(&["broken", "fine", "odd"]),
    );
    assert_eq!(
        said(&report),
        [
            "fail syntax: `broken` in en: the text is no ICU MessageFormat: a case, or } should be \
             here (at byte 23) at messages/en.json",
            "ok checked: 3 messages in 1 catalogs of the source language, held to 1 languages",
        ]
    );
}

#[test]
fn a_translation_is_held_to_its_limit_the_glossary_and_the_style_guide() {
    let mut project = project();
    let glossary = Glossary::read(
        "glossary.toml",
        "[[term]]\nsource = \"Goodbye\"\nlocale.nl = \"Tot ziens\"\n",
    )
    .unwrap();
    project.glossary = Some(glossary);
    let guide = "+++\nformality = \"formal\"\n[markers]\ninformal = [\"bestand\"]\n+++\n";
    let guide = StyleGuide::read(&locale("nl"), ".reef/style/nl.md", guide).unwrap();
    project.styles.insert(locale("nl"), guide);
    if let Some(dutch) = project.targets.first_mut() {
        dutch.catalog.entries[2] = plain("app.bye", "Dag dag");
        dutch
            .limits
            .insert(Key::new("app.pay"), Limit::characters(8));
    }
    let report = check(
        &project,
        &config("[checks]\nplaceholders = \"off\"\nmissing = \"off\"\n"),
        &used(&["app.hello", "app.pay", "app.bye", "app.files"]),
    );
    assert_eq!(
        said(&report),
        [
            "fail read: passed over: it cannot be read: a `,` should be here at lang/fr/app.php",
            "fail state: line 1: this is not a record at .reef/state/de/lang/de/app.php.jsonl",
            "warn conflict: `app.hello` was moved on two branches, to `machine` and `reviewed`; \
             choose where it stands at lang/nl/app.php",
            "warn orphans: 1 in nl and not in the source: `app.gone` at lang/nl/app.php",
            "warn outdated: 2 in nl whose source changed since: `app.pay`, `app.bye` \
             at lang/nl/app.php",
            "fail glossary: `app.bye` in nl: `Goodbye` is translated as `Tot ziens`, which is \
             not here at lang/nl/app.php",
            "warn formality: `app.files` in nl [one]: `bestand` addresses the reader \
             informally, and the style guide asks for it formally at lang/nl/app.php",
            "warn length: `app.pay` in nl: the text has 16 characters, more than the 8 it may \
             at lang/nl/app.php",
            "ok checked: 4 messages in 1 catalogs of the source language, held to 2 languages",
        ]
    );
}

#[test]
fn a_message_is_counted_once_and_a_blank_one_not_at_all() {
    let english = catalog(
        "lang/en.json",
        "en",
        vec![plain("a", "A"), plain("a", "B"), plain("b", "")],
    );
    let entries: Vec<&str> = keys(&english).map(|entry| entry.key.as_str()).collect();
    assert_eq!(entries, ["a"]);
    assert!(blank(&plain("b", "")));
    assert!(!blank(&plain("b", " ")));
}

#[test]
fn a_wrong_condition_does_not_hide_behind_missing() {
    let variant = |category: &str, text: &str| Variant {
        when: vec![When::Plural(category.to_owned())],
        text: text.to_owned(),
    };
    let files = |variants: Vec<Variant>| Message {
        syntax: Syntax::Plain,
        variants,
    };
    let english = catalog(
        "lang/en.json",
        "en",
        vec![entry(
            "Files",
            files(vec![
                variant("one", ":count file"),
                variant("other", ":count files"),
            ]),
        )],
    );
    // An empty `one`, which is a translation Dutch does not have yet, and a
    // second `other` that drops the count.
    let dutch = catalog(
        "lang/nl.json",
        "nl",
        vec![entry(
            "Files",
            files(vec![
                variant("one", ""),
                variant("other", ":count bestanden"),
                variant("other", "bestanden"),
            ]),
        )],
    );
    let project = Project {
        sources: vec![Source {
            path: "lang/en.json".to_owned(),
            format: FormatId::LaravelJson,
            kept: Vec::new(),
            faults: Vec::new(),
            libraries: BTreeMap::new(),
            catalog: english,
        }],
        targets: vec![Target {
            source: 0,
            path: "lang/nl.json".to_owned(),
            catalog: dutch,
            outdated: BTreeSet::new(),
            limits: BTreeMap::new(),
        }],
        ..Project::default()
    };
    let config = config(
        "[checks]\nmissing = \"warn\"\nunused = \"off\"\nunknown = \"off\"\nhardcoded = \"off\"\n",
    );
    let report = check(&project, &config, &Usages::Unscanned(String::new()));
    assert_eq!(
        said(&report),
        [
            "warn missing: `Files` in nl [one]: the text is empty at lang/nl.json",
            "fail placeholders: `Files` in nl [other]: `:count` is missing at lang/nl.json",
            "fail plurals: `Files` in nl [other]: there is more than one text for it at \
             lang/nl.json",
            "ok checked: 1 messages in 1 catalogs of the source language, held to 1 languages",
        ]
    );
    assert_eq!(report.exit_code(ExitCodes::FAILURES), 1);
}

#[test]
fn a_file_the_gate_cannot_read_fails_it_whatever_the_checks_are_set_to() {
    let quiet = config(
        "[checks]\nmissing = \"off\"\nunused = \"off\"\nunknown = \"off\"\norphans = \"off\"\noutdated = \"off\"\n\
         placeholders = \"off\"\nmarkup = \"off\"\nsyntax = \"off\"\nplurals = \"off\"\n\
         glossary = \"off\"\nformality = \"off\"\nlength = \"off\"\nhardcoded = \"off\"\n",
    );
    let unread = |project: Project| {
        let report = check(&project, &quiet, &Usages::Unscanned(String::new()));
        (said(&report), report.exit_code(ExitCodes::FAILURES))
    };
    let checked =
        "warn checked: 0 messages in 0 catalogs of the source language, held to 0 languages";
    let note = |path: &str, what: &str| Note {
        path: path.to_owned(),
        what: what.to_owned(),
    };
    assert_eq!(
        unread(Project {
            passed: vec![note(
                "lang/nl.json",
                "it is not UTF-8 text, which is all Reef writes"
            )],
            ..Project::default()
        }),
        (
            vec![
                "fail read: passed over: it is not UTF-8 text, which is all Reef writes at \
                 lang/nl.json"
                    .to_owned(),
                checked.to_owned()
            ],
            1
        )
    );
    assert_eq!(
        unread(Project {
            unkept: vec![note(
                ".reef/state/nl/lang/nl.json.jsonl",
                "line 2: this is not a record"
            )],
            ..Project::default()
        }),
        (
            vec![
                "fail state: line 2: this is not a record at .reef/state/nl/lang/nl.json.jsonl"
                    .to_owned(),
                checked.to_owned()
            ],
            1
        )
    );
    // A key in conflict is read: it warns.
    assert_eq!(
        unread(Project {
            conflicts: vec![note("lang/nl.json", "`a` was moved on two branches")],
            ..Project::default()
        }),
        (
            vec![
                "warn conflict: `a` was moved on two branches at lang/nl.json".to_owned(),
                checked.to_owned()
            ],
            0
        )
    );
}

#[test]
fn a_language_that_splits_its_counts_otherwise_passes_the_gate() {
    use crate::text::tests::counts;
    let english = counts(&[
        ((Some(1), Some(1)), ":count digit entered"),
        ((Some(2), None), ":count digits entered"),
    ]);
    let polish = counts(&[
        ((Some(1), Some(1)), "wpisana :count cyfra"),
        ((Some(2), Some(4)), "wpisane :count cyfry"),
        ((Some(5), None), "wpisanych :count cyfr"),
    ]);
    let project = Project {
        sources: vec![Source {
            path: "lang/en/auth.php".to_owned(),
            format: FormatId::LaravelPhp,
            kept: Vec::new(),
            faults: Vec::new(),
            libraries: BTreeMap::new(),
            catalog: catalog(
                "lang/en/auth.php",
                "en",
                vec![entry("auth.digits", english)],
            ),
        }],
        targets: vec![Target {
            source: 0,
            path: "lang/pl/auth.php".to_owned(),
            catalog: catalog("lang/pl/auth.php", "pl", vec![entry("auth.digits", polish)]),
            outdated: BTreeSet::new(),
            limits: BTreeMap::new(),
        }],
        ..Project::default()
    };
    let text = "[project]\nsource = \"en\"\nlocales = [\"pl\"]\n[checks]\nunused = \"off\"\nunknown = \"off\"\n\
                hardcoded = \"off\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let report = check(&project, &config, &Usages::Unscanned(String::new()));
    assert_eq!(
        said(&report),
        ["ok checked: 1 messages in 1 catalogs of the source language, held to 1 languages"]
    );
    assert_eq!(report.exit_code(ExitCodes::FAILURES), 0);
}

/// What is said of code that asks for keys that are not there, with `more` in
/// `reef.toml`: each finding with its line.
fn asked(more: &str, passed: Vec<Note>) -> Vec<String> {
    let one = |key: &str, path: &str, line: u32, sure: bool| Unknown {
        key: key.to_owned(),
        path: path.to_owned(),
        line,
        sure,
    };
    let usages = Usages::Scanned(Used {
        keys: BTreeSet::new(),
        passed: BTreeMap::new(),
        handed: BTreeSet::new(),
        unknown: vec![
            one("auth.typo", "app/B.php", 9, true),
            one("auth.typo", "app/B.php", 4, true),
            one("Save", "app/B.php", 7, false),
            one("gone.*", "app/B.php", 2, false),
            one("a.b", "app/A.php", 3, true),
        ],
        hardcoded: Vec::new(),
    });
    let project = Project {
        passed,
        ..Project::default()
    };
    let config = config(&format!(
        "[scan]\nhardcoded = {{ enabled = false }}\n{more}"
    ));
    let report = check(&project, &config, &usages);
    let findings = report.checks().iter().filter(|one| one.id() == "unknown");
    let findings = findings.map(|checked| {
        let finding = checked.finding();
        let at = finding.location().unwrap();
        let (file, line) = (at.file(), at.line().unwrap());
        format!(
            "{} {file}:{line} {}",
            finding.status().as_str(),
            finding.what()
        )
    });
    findings.collect()
}

#[test]
fn a_key_that_is_not_there_fails_where_that_is_certain_and_is_named_where_it_is_not() {
    let certain = [
        "fail app/A.php:3 no catalog has `a.b` (line 3)",
        "fail app/B.php:4 no catalog has `auth.typo` (lines 4, 9)",
    ];
    let perhaps =
        "warn app/B.php:2 2 that perhaps no catalog has: `Save` (line 7), `gone.*` (line 2)";
    let mut preset = asked("", Vec::new());
    preset.sort();
    assert_eq!(preset, [certain[0], certain[1], perhaps]);
    let quiet = asked("[checks]\nunknown = { unsure = \"off\" }\n", Vec::new());
    assert_eq!(quiet, certain);
    let only = "[checks]\nunknown = { default = \"off\", unsure = \"warn\" }\n";
    assert_eq!(asked(only, Vec::new()), [perhaps]);
    assert_eq!(asked("[checks]\nunknown = \"off\"\n", Vec::new()), [""; 0]);
    let strict = asked("[checks]\nunknown = { unsure = \"error\" }\n", Vec::new());
    assert!(
        strict.iter().all(|said| said.starts_with("fail")),
        "{strict:?}"
    );
    // A catalog that was passed over may have every one of them.
    let passed = vec![Note {
        path: "lang/en/auth.php".to_owned(),
        what: "it cannot be read".to_owned(),
    }];
    assert_eq!(
        asked("", passed),
        [
            "warn app/A.php:3 1 that perhaps no catalog has: `a.b` (line 3)",
            "warn app/B.php:2 3 that perhaps no catalog has: `Save` (line 7), `auth.typo` \
             (lines 4, 9), `gone.*` (line 2)",
        ]
    );
}

#[test]
fn a_translation_is_held_to_what_the_code_passes_where_it_is_known() {
    let of = |tag: &str, text: &str| {
        let path = format!("lang/{tag}/time.php");
        catalog(&path, tag, vec![plain("time.took", text)])
    };
    let project = Project {
        sources: vec![Source {
            path: "lang/en/time.php".to_owned(),
            format: FormatId::LaravelPhp,
            catalog: of("en", "Took :nm"),
            kept: Vec::new(),
            faults: Vec::new(),
            libraries: BTreeMap::new(),
        }],
        targets: vec![Target {
            source: 0,
            path: "lang/nl/time.php".to_owned(),
            catalog: of("nl", "Duurde :nmin"),
            outdated: BTreeSet::new(),
            limits: BTreeMap::new(),
        }],
        ..Project::default()
    };
    let fails = |passed: &[(&str, &str)], handed: &[&str]| {
        let passed = passed
            .iter()
            .map(|(key, name)| (Key::new(*key), vec![(*name).to_owned()]));
        let usages = Usages::Scanned(Used {
            passed: passed.collect(),
            handed: handed.iter().map(|key| Key::new(*key)).collect(),
            ..Used::default()
        });
        let config = config("[checks]\nunused = \"off\"\nhardcoded = \"off\"\n");
        let said = said(&check(&project, &config, &usages));
        let of = |starts: &str| said.iter().filter(|said| said.starts_with(starts)).count();
        (of("fail placeholders"), of("warn placeholders"))
    };
    assert_eq!(fails(&[("time.took", "n")], &[]), (0, 0));
    assert_eq!(fails(&[("time.gone", "n")], &[]), (2, 0));
    assert_eq!(fails(&[], &[]), (2, 0));
    // Handed to a helper that may pass anything, it is not certain; what is
    // known of it is.
    assert_eq!(fails(&[], &["time.gone"]), (2, 0));
    assert_eq!(fails(&[], &["time.took"]), (0, 2));
    assert_eq!(fails(&[("time.took", "x")], &["time.took"]), (2, 0));
}

/// The findings of `texts`, each in a file at a line, in `project`.
fn hardcoded_in(project: &Project, more: &str, texts: &[(&str, u32, &str)]) -> Vec<String> {
    let hardcoded = texts.iter().map(|(path, line, text)| Hardcoded {
        text: (*text).to_owned(),
        path: (*path).to_owned(),
        line: *line,
    });
    let usages = Usages::Scanned(Used {
        hardcoded: hardcoded.collect(),
        ..Used::default()
    });
    let report = check(project, &config(more), &usages);
    let found = report.checks().iter();
    let found = found.filter(|checked| checked.id() == "hardcoded");
    found
        .map(|checked| {
            let finding = checked.finding();
            let at = finding.location().unwrap();
            let line = at.line().unwrap();
            let status = finding.status().as_str();
            format!("{status} {}:{line} {}", at.file(), finding.what())
        })
        .collect()
}

#[test]
fn the_texts_of_one_file_are_one_finding() {
    let texts = [
        ("b.php", 9, "Save it"),
        ("a.php", 8, "Pay now"),
        ("b.php", 2, "Your cart"),
        ("b.php", 4, "Save it"),
    ];
    let said = |more: &str| hardcoded_in(&Project::default(), more, &texts);
    let both = [
        "warn a.php:8 1 written in the code: `Pay now` (line 8)",
        "warn b.php:2 2 written in the code: `Your cart` (line 2), `Save it` (lines 4, 9)",
    ];
    assert_eq!(said(""), both);
    assert_eq!(
        said("[checks]\nhardcoded = \"error\"\n"),
        both.map(|said| said.replace("warn", "fail"))
    );
    assert_eq!(said("[checks]\nhardcoded = \"off\"\n"), [""; 0]);
    assert_eq!(said("[scan]\nhardcoded = { enabled = false }\n"), [""; 0]);
}

#[test]
fn a_name_that_is_kept_in_every_language_is_no_text() {
    let mut project = Project::default();
    let texts = [
        ("a.php", 1, "© Acme"),
        ("a.php", 2, "Goodbye"),
        ("a.php", 3, "Acme pays"),
    ];
    let both = "warn a.php:1 3 written in the code: `© Acme` (line 1), `Goodbye` (line 2), \
                `Acme pays` (line 3)";
    assert_eq!(hardcoded_in(&project, "", &texts), [both]);
    let glossary = "[[term]]\nsource = \"Acme\"\nkeep = true\n[[term]]\nsource = \"Goodbye\"\n\
                    locale.nl = \"Dag\"\n";
    project.glossary = Some(Glossary::read("glossary.toml", glossary).unwrap());
    let one = "warn a.php:2 2 written in the code: `Goodbye` (line 2), `Acme pays` (line 3)";
    assert_eq!(hardcoded_in(&project, "", &texts), [one]);
}

#[test]
fn a_name_the_translations_keep_is_learned_from_them() {
    let project = crate::names::tests::project(&[
        (
            "Welcome to Acme",
            ["Welkom bij Acme", "Willkommen bei Acme"],
        ),
        ("Acme is closed", ["Acme is dicht", "Acme bleibt zu"]),
    ]);
    let texts = [("a.php", 1, "Acme"), ("a.php", 2, "Welcome")];
    assert_eq!(
        hardcoded_in(&project, "", &texts),
        ["warn a.php:2 1 written in the code: `Welcome` (line 2)"]
    );
    assert_eq!(
        hardcoded_in(
            &project,
            "[scan]\nhardcoded = { learn_names = false }\n",
            &texts
        ),
        ["warn a.php:1 2 written in the code: `Acme` (line 1), `Welcome` (line 2)"]
    );
}
