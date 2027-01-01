use lunarlight_doctor::ExitCodes;

use super::*;
use crate::project::tests::{config, said};
use crate::project::{Project as Gathered, Source, Unknown, Usages, Used, check};
use crate::text::tests::locale;

fn paths(of: &[&str]) -> Vec<String> {
    of.iter().map(|path| (*path).to_owned()).collect()
}

const MODULES: &str = "[[catalog]]
format = \"laravel-php\"
path = \"Modules/*/lang/{locale}/*.php\"
[[catalog]]
format = \"laravel-php\"
path = \"Modules/Tax/lang/{locale}/*.php\"
namespace = \"vat\"
";

#[test]
fn a_catalog_that_leads_to_no_source_is_named_with_what_it_leads_to() {
    let config = config(MODULES);
    let of = |of: &[&str]| Unsourced::of(&config, &paths(of));
    let whole = of(&[
        "Modules/Shop/lang/en/page.php",
        "Modules/Shop/lang/nl/page.php",
        "Modules/Tax/lang/en/page.php",
        "Modules/Tax/lang/de/page.php",
    ]);
    assert_eq!(whole, Unsourced::default());
    // Every file of the first is one of the second too, which has it: neither
    // leads nowhere.
    let taken = of(&["Modules/Tax/lang/en/page.php"]);
    assert_eq!(taken, Unsourced::default());
    let without = of(&[
        "Modules/Shop/lang/en/page.php",
        "Modules/Tax/lang/nl/page.php",
        "Modules/Tax/lang/de/page.php",
        // In no language of the project.
        "Modules/Tax/lang/fr/page.php",
    ]);
    assert_eq!(
        without,
        Unsourced {
            catalogs: vec![Sourceless {
                catalog: 1,
                files: paths(&[
                    "Modules/Tax/lang/nl/page.php",
                    "Modules/Tax/lang/de/page.php"
                ]),
            }],
            files: BTreeMap::new(),
        }
    );
    assert_eq!(of(&[]).catalogs.len(), 2);
}

#[test]
fn a_translated_file_whose_source_file_is_missing_is_named() {
    let config = config(&format!(
        "{MODULES}[[catalog]]\nformat = \"markdown\"\npath = \"docs/**/*.md\"\n\
         layout = \"directory\"\n"
    ));
    let found = Unsourced::of(
        &config,
        &paths(&[
            "Modules/Shop/lang/en/page.php",
            "Modules/Shop/lang/nl/page.php",
            "Modules/Shop/lang/nl/old.php",
            "Modules/Bank/lang/de/page.php",
            "Modules/Tax/lang/en/page.php",
            "docs/guide/start.md",
            "docs/nl/guide/start.md",
            "docs/nl/start.md",
        ]),
    );
    assert_eq!(found.catalogs, []);
    let files: Vec<(&str, &str)> = found
        .files
        .iter()
        .map(|(path, locale)| (path.as_str(), locale.as_str()))
        .collect();
    assert_eq!(
        files,
        [
            ("Modules/Bank/lang/de/page.php", "de"),
            ("Modules/Shop/lang/nl/old.php", "nl"),
            ("docs/nl/start.md", "nl"),
        ]
    );
}

#[test]
fn what_is_said_names_the_path_and_no_more_than_ten_files() {
    let config = config(
        "[[catalog]]\nformat = \"po\"\npath = \"po/{locale}.po\"\n\
         [[catalog]]\nformat = \"android\"\npath = \"res/values-{locale}/strings.xml\"\n\
         source = \"res/values/strings.xml\"\n",
    );
    let of = |catalog: usize, count: usize| {
        let files = (0..count).map(|at| format!("{at}.po")).collect();
        Sourceless { catalog, files }.said(&config)
    };
    let nowhere = "`po/{locale}.po` leads to no file in `en`, the source language";
    assert_eq!(of(0, 0), nowhere);
    let named = |count: usize| {
        let named: Vec<String> = (0..count).map(|at| format!("`{at}.po`")).collect();
        format!("{nowhere}; translated without one: {}", named.join(", "))
    };
    assert_eq!(of(0, 1), named(1));
    assert_eq!(of(0, 10), named(10));
    assert_eq!(of(0, 12), format!("{}, and 2 more", named(10)));
    assert_eq!(
        of(1, 0),
        "neither `res/values-{locale}/strings.xml` nor its `source`, `res/values/strings.xml`, \
         leads to a file in `en`, the source language"
    );
}

#[test]
fn a_doctor_says_whether_every_catalog_is_there() {
    let config = config(MODULES);
    let of = |of: &[&str]| {
        let mut report = Report::new("reef doctor");
        sourced(&config, &paths(of), &mut report);
        said(&report)
    };
    assert_eq!(
        of(&["Modules/Shop/lang/en/page.php"]),
        [
            "fail source: `Modules/Tax/lang/{locale}/*.php` leads to no file in `en`, the source \
             language at reef.toml"
        ]
    );
    assert_eq!(
        of(&["Modules/Tax/lang/en/page.php"]),
        ["ok source: every `[[catalog]]` leads to files in `en`"]
    );
    let mut report = Report::new("reef doctor");
    sourced(&crate::project::tests::config(""), &[], &mut report);
    assert_eq!(said(&report), Vec::<String>::new());
}

#[test]
fn the_gate_fails_for_a_catalog_and_holds_a_file_to_orphans() {
    let gathered = Gathered {
        sources: vec![Source {
            path: "lang/en/app.php".to_owned(),
            format: reef_model::FormatId::LaravelPhp,
            catalog: crate::project::tests::catalog("lang/en/app.php", "en", Vec::new()),
            kept: Vec::new(),
            faults: Vec::new(),
            libraries: BTreeMap::new(),
        }],
        unsourced: Unsourced {
            catalogs: vec![Sourceless {
                catalog: 1,
                files: Vec::new(),
            }],
            files: BTreeMap::from([
                ("lang/de/old.php".to_owned(), locale("de")),
                ("lang/nl/old.php".to_owned(), locale("nl")),
            ]),
        },
        ..Gathered::default()
    };
    let checks = |orphans: &str| {
        let config = config(&format!("{MODULES}[checks]\norphans = {orphans}\n"));
        let report = check(&gathered, &config, &Usages::Unscanned(String::new()));
        let text = report.text().to_string();
        let said = said(&report).into_iter();
        let said: Vec<String> = said.filter(|said| !said.starts_with("skip")).collect();
        (said, report.exit_code(ExitCodes::FAILURES), text)
    };
    let failure = "fail source: `Modules/Tax/lang/{locale}/*.php` leads to no file in `en`, the \
                   source language at reef.toml";
    let checked =
        "ok checked: 0 messages in 1 catalogs of the source language, held to 0 languages";
    let (said, code, text) = checks("{ default = \"warn\", locale = { de = \"off\" } }");
    assert_eq!(
        said,
        [
            failure,
            "warn orphans: a file in nl with none beside it in en at lang/nl/old.php",
            checked
        ]
    );
    assert_eq!(code, 1);
    assert!(
        text.contains(
            "  means: nothing of it is checked or translated again\n  todo:  give it a file in \
             the source language, or remove it\n"
        ),
        "{text}"
    );
    assert!(text.contains("  at:    reef.toml:9:1\n"), "{text}");
    let (said, ..) = checks("\"error\"");
    assert!(
        said[1].starts_with("fail orphans: a file in de"),
        "{said:?}"
    );
}

#[test]
fn a_key_that_a_catalog_without_a_source_may_have_is_not_certain_to_be_missing() {
    let config = config(&format!("{MODULES}[checks]\nhardcoded = \"off\"\n"));
    let usages = Usages::Scanned(Used {
        unknown: vec![Unknown {
            key: "vat::page.title".to_owned(),
            path: "app/Tax.php".to_owned(),
            line: 3,
            sure: true,
        }],
        ..Used::default()
    });
    let of = |catalogs: Vec<Sourceless>| {
        let gathered = Gathered {
            unsourced: Unsourced {
                catalogs,
                ..Unsourced::default()
            },
            ..Gathered::default()
        };
        let said = said(&check(&gathered, &config, &usages));
        said.into_iter().find(|said| said.contains(" unknown: "))
    };
    let certain = of(Vec::new()).unwrap();
    assert!(certain.starts_with("fail "), "{certain}");
    let sourceless = Sourceless {
        catalog: 1,
        files: Vec::new(),
    };
    let perhaps = of(vec![sourceless]).unwrap();
    assert!(perhaps.starts_with("warn "), "{perhaps}");
}
