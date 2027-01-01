use std::collections::{BTreeMap, BTreeSet};

use lunarlight_doctor::ExitCodes;
use reef_model::FormatId;

use super::*;
use crate::project::tests::{catalog, config, plain, project, said};
use crate::project::{Note, Source, Target, Used, check};
use crate::text::tests::locale;

#[test]
fn a_list_of_keys_says_what_they_are() {
    let keys = [Key::new("a"), Key::new("b.c")];
    let nl = locale("nl");
    assert_eq!(
        listed(Check::Missing, &nl, &keys),
        "2 not translated into nl: `a`, `b.c`"
    );
    assert_eq!(
        listed(Check::Unused, &nl, &keys),
        "2 used by no code: `a`, `b.c`"
    );
    assert_eq!(
        listed(Check::Orphans, &nl, &keys),
        "2 in nl and not in the source: `a`, `b.c`"
    );
    assert_eq!(
        listed(Check::Outdated, &nl, &keys[..1]),
        "1 in nl whose source changed since: `a`"
    );
}

#[test]
fn each_check_has_a_title_and_says_what_it_means_and_what_to_do() {
    let titles: Vec<&str> = explained().map(|about| about.title).collect();
    assert_eq!(
        titles,
        [
            "Missing translations",
            "Unused keys",
            "Unknown keys",
            "Orphan keys",
            "Outdated translations",
            "Placeholders",
            "Markup",
            "Syntax",
            "Plurals",
            "Glossary",
            "Formality",
            "Length",
            "Hard-coded text",
            "A file",
            "A catalog without a source",
            "A state sidecar",
            "A key in conflict"
        ]
    );
    let codes: Vec<&str> = explained().map(|about| about.code).collect();
    assert_eq!(codes[..3], ["missing", "unused", "unknown"]);
    assert_eq!(
        codes[12..],
        ["hardcoded", "read", "source", "state", "conflict"]
    );
    for about in explained() {
        assert!(
            !about.means.is_empty() && !about.todo.is_empty(),
            "{about:?}"
        );
    }
    assert_eq!(
        described(Check::Missing),
        (
            "Missing translations",
            "the app shows the source text, or the key, in their place",
            "translate them, with `reef translate` or by hand"
        )
    );
}

#[test]
fn a_report_reads_as_lines_for_a_person() {
    let usages = Usages::Scanned(Used {
        keys: ["app.hello", "app.files"].map(Key::new).into(),
        passed: BTreeMap::new(),
        handed: BTreeSet::new(),
        unknown: Vec::new(),
        hardcoded: Vec::new(),
    });
    let report = check(
        &project(),
        &config("[checks]\nhardcoded = \"off\"\n"),
        &usages,
    );
    let text = report.text().to_string();
    assert!(
        text.starts_with(
            "[fail] read: A file\n  what:  passed over: it cannot be read: a `,` should be here\n  \
             means: nothing of it is checked\n  todo:  put it right, and run again\n  \
             at:    lang/fr/app.php\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "[fail] placeholders: Placeholders\n  what:  `app.hello` in nl: `:name` is missing\n  \
             means: the app fills in other values than the source asks for, or shows a \
             placeholder as it is\n  todo:  write each placeholder of the source as the source \
             writes it\n  at:    lang/nl/app.php\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "[fail] state: A state sidecar\n  what:  line 1: this is not a record\n  means: where \
             each translation of its catalog stands is not known, so `outdated` is not checked \
             there\n  todo:  put it right, or remove the line it names, and run again\n  \
             at:    .reef/state/de/lang/de/app.php.jsonl\n[warn] conflict: A key in conflict\n  \
             what:  `app.hello` was moved on two branches, to `machine` and `reviewed`; choose \
             where it stands\n  means: two branches moved where its translation stands apart, \
             and nothing of it is written until someone chooses\n  todo:  choose where it \
             stands\n  at:    lang/nl/app.php\n"
        ),
        "{text}"
    );
    assert!(
        text.ends_with("[fail] reef check: 4 failed, 7 warned, 1 ok, 0 skipped\n"),
        "{text}"
    );
    assert_eq!(report.name(), NAME);
}

/// A project whose keys and texts are written to drive a GitHub Actions
/// runner: a line break that starts a workflow command, the escape of one,
/// and a carriage return.
fn hostile() -> crate::project::Project {
    let key = "Save\n::set-output name=leak::1\r\n::add-mask::x%0A::error::forged";
    let english = catalog("lang/en.json", "en", vec![plain(key, "Save :name")]);
    let dutch = catalog(
        "lang/nl.json",
        "nl",
        vec![
            plain(
                key,
                "Opslaan :naam\n::warning file=x::forged%0D%0A::stop-commands::t",
            ),
            plain("Orphan\n::add-mask::secret", "x"),
        ],
    );
    crate::project::Project {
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
            outdated: BTreeSet::from([Key::new(key)]),
            limits: BTreeMap::new(),
        }],
        passed: vec![Note {
            path: "lang/\n::error::x.json".to_owned(),
            what: "it cannot be read\n::add-mask::y".to_owned(),
        }],
        conflicts: vec![Note {
            path: "lang/nl.json".to_owned(),
            what: "`Orphan\n::add-mask::secret` was moved on two branches".to_owned(),
        }],
        ..crate::project::Project::default()
    }
}

#[test]
fn no_key_or_text_of_a_catalog_can_write_a_workflow_command() {
    let report = check(
        &hostile(),
        &config(""),
        &Usages::Unscanned("not\n::set-output name=x::y".to_owned()),
    );
    let annotations = report.github().to_string();
    let lines: Vec<&str> = annotations.lines().collect();
    // One annotation for each finding but the one that holds, each on one
    // line of its own that starts as Reef started it: what the catalog wrote
    // as a line break is written as `%0A`, which the runner reads back as a
    // line of the annotation's message and never as a command, and what it
    // wrote as `%0A` is written as `%250A`, which the runner reads back as it
    // was written.
    let key = "`Save%0A::set-output name=leak::1%0D%0A::add-mask::x%250A::error::forged`";
    let placeholders = "%0Athe app fills in other values than the source asks for, or shows a \
                        placeholder as it is%0Awrite each placeholder of the source as the source \
                        writes it";
    assert_eq!(
        lines,
        [
            "::error title=reef check%3A A file,file=lang/%0A%3A%3Aerror%3A%3Ax.json::passed \
             over: it cannot be read%0A::add-mask::y%0Anothing of it is checked%0Aput it right, \
             and run again"
                .to_owned(),
            "::warning title=reef check%3A A key in conflict,file=lang/nl.json::`Orphan%0A::add-mask::\
             secret` was moved on two branches%0Atwo branches moved where its translation stands \
             apart, and nothing of it is written until someone chooses%0Achoose where it stands"
                .to_owned(),
            "::warning title=reef check%3A Orphan keys,file=lang/nl.json::1 in nl and not in the \
             source: `Orphan%0A::add-mask::secret`%0Ano source text says what they should say, \
             and the app does not ask for them%0Aremove them, or give them a source text"
                .to_owned(),
            format!(
                "::warning title=reef check%3A Outdated translations,file=lang/nl.json::1 in nl \
                 whose source changed since: {key}%0Athey translate a source text that has \
                 changed since%0Atranslate them again, with `reef translate --outdated` or by hand"
            ),
            format!(
                "::error title=reef check%3A Placeholders,file=lang/nl.json::{key} in nl: `:name` \
                 is missing{placeholders}"
            ),
            format!(
                "::error title=reef check%3A Placeholders,file=lang/nl.json::{key} in nl: `:naam` \
                 is no placeholder of the message{placeholders}"
            ),
            "::notice title=reef check%3A Unused keys::not%0A::set-output name=x::y".to_owned(),
            "::notice title=reef check%3A Unknown keys::not%0A::set-output name=x::y".to_owned(),
            "::notice title=reef check%3A Hard-coded text::not%0A::set-output name=x::y".to_owned(),
        ]
    );
    assert_eq!(lines.len(), report.checks().len() - 1);
    assert!(!annotations.contains('\r'), "{annotations}");
    assert_eq!(report.exit_code(ExitCodes::FAILURES), 1);
    // A person's lines continue a value on a line that starts with `  | `.
    for line in report.text().to_string().lines() {
        assert!(!line.starts_with("::"), "{line}");
    }
}

#[test]
fn a_report_is_written_for_each_reader() {
    let report = check(&hostile(), &config(""), &Usages::Scanned(Used::default()));
    let json = report.json().to_string();
    assert!(json.starts_with("{\"version\":"), "{json}");
    assert!(json.contains("\"name\":\"reef check\""), "{json}");
    let markdown = report.markdown().to_string();
    assert!(markdown.starts_with("## reef check: fail\n"), "{markdown}");
    assert!(!markdown.contains("\n::"), "{markdown}");
    let sarif = report.sarif().to_string();
    assert!(sarif.contains("\"version\":\"2.1.0\""), "{sarif}");
    let names: Vec<String> = said(&report);
    assert_eq!(names.len(), 8, "{names:#?}");
}

#[test]
fn nothing_code_is_written_with_can_write_a_workflow_command() {
    let unknown = |sure: bool| crate::Unknown {
        key: "a\n::add-mask::b".to_owned(),
        path: "app/\n::error::x.php".to_owned(),
        line: 7,
        sure,
    };
    let usages = Usages::Scanned(Used {
        keys: BTreeSet::new(),
        passed: BTreeMap::new(),
        handed: BTreeSet::new(),
        unknown: vec![unknown(true), unknown(false)],
        hardcoded: vec![crate::Hardcoded {
            text: "a\n::add-mask::b%0A".to_owned(),
            path: "app/\n::error::x.php".to_owned(),
            line: 7,
        }],
    });
    let config = config("");
    let report = check(&crate::Project::default(), &config, &usages);
    let annotations = report.github().to_string();
    let lines: Vec<&str> = annotations.lines().collect();
    assert_eq!(lines.len(), 4, "{annotations}");
    let file = "file=app/%0A%3A%3Aerror%3A%3Ax.php,line=7";
    for (line, starts) in lines.iter().zip([
        format!("::warning title=reef check%3A Unknown keys,{file}::1 that perhaps no catalog has: `a%0A::add-mask::b` (line 7)"),
        format!("::error title=reef check%3A Unknown keys,{file}::no catalog has `a%0A::add-mask::b` (line 7)"),
        format!("::warning title=reef check%3A Hard-coded text,{file}::1 written in the code: `a%0A::add-mask::b%250A` (line 7)"),
    ]) {
        assert!(line.starts_with(&starts), "{line}");
    }
}

#[test]
fn the_texts_of_a_file_are_quoted_short_and_not_without_end() {
    let redactor = Redactor::builder().build().unwrap();
    let texts = |count: u32, text: &str| -> Vec<Asked> {
        let each = (1..=count).map(|line| Asked {
            key: text.to_owned(),
            lines: vec![line],
        });
        each.collect()
    };
    let said = |texts: &[Asked]| hardcoded(texts, Some(&redactor));
    let ten = said(&texts(10, "Pay"));
    assert!(ten.starts_with("10 written in the code: `Pay` (line 1), "));
    assert!(ten.ends_with(", `Pay` (line 10)"), "{ten}");
    let more = said(&texts(12, "Pay"));
    assert!(more.starts_with("12 written"), "{more}");
    assert!(more.ends_with(", `Pay` (line 10), and 2 more"), "{more}");
    let long = "é".repeat(60);
    assert_eq!(
        said(&texts(1, &long)),
        format!("1 written in the code: `{long}` (line 1)")
    );
    assert_eq!(
        said(&texts(1, &format!("{long}é"))),
        format!("1 written in the code: `{long}…` (line 1)")
    );
}

#[test]
fn a_credential_in_a_text_is_not_shown() {
    let redactor = Redactor::builder().build().unwrap();
    // Made as it is read, so that no scan of this repository finds one.
    let token = format!("ghp_{}", "a1B2c3D4e5F6".repeat(3));
    let text = [Asked {
        key: format!("Sign in to the service with the token {token} today"),
        lines: vec![3],
    }];
    let said = hardcoded(&text, Some(&redactor));
    assert!(said.contains("with the token [REDACTED"), "{said}");
    assert!(!said.contains("ghp_"), "{said}");
    // Without what would find one, no text is shown.
    assert_eq!(
        hardcoded(&text, None),
        "1 written in the code: `…` (line 3)"
    );
}
