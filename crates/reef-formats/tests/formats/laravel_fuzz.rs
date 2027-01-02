//! Laravel's files, damaged at random many times over: a reader never ends the
//! process, and what it reads it writes back as it was.
//!
//! The rounds are few, so the suite stays quick. `just fuzz` runs for as long as
//! it is told, by other rounds and seeds (`REEF_FUZZ_ROUNDS`, `REEF_FUZZ_SEED`).

use reef_formats::{Change, File, places};
use reef_model::{CatalogFiles, FormatId, Project, Syntax};

use crate::damage::{Random, damage, rounds};

/// What is put into a file: what PHP, JSON and Laravel's texts are made of.
const PIECES: [&str; 36] = [
    "'",
    "\"",
    "\\",
    "\\'",
    "\\\"",
    "$",
    "{$",
    "${",
    "\\u{1F600}",
    "\\x41",
    "\\101",
    "[",
    "]",
    "(",
    ")",
    "{",
    "}",
    ",",
    "=>",
    ";",
    "array(",
    "<<<EOT\nx\nEOT",
    "<?php",
    "?>",
    "//",
    "#",
    "/*",
    "*/",
    "/** a */\n",
    "|",
    "{0}",
    "[2,*]",
    ":name",
    "\n",
    "\r\n",
    "é",
];

fn fuzz(format: FormatId, path: &str, pattern: &str, seeds: &[&str]) {
    let catalog = CatalogFiles {
        format,
        path: pattern.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        namespace: None,
        front_matter: vec![],
        states: None,
    };
    let format = reef_formats::format(format).expect("it is a format");
    let project = Project {
        source: "en".parse().expect("it is a tag"),
        locales: vec!["nl".parse().expect("it is a tag")],
        catalogs: vec![],
        roots: vec![],
    };
    let places = places(&project, &catalog, &[path.to_owned()]);
    let mut random = Random::from(0x1a7a_7e1a_7a7e_1a7a);
    for seed in seeds {
        for _ in 0..rounds(200) {
            let text = damage(seed, &PIECES, &mut random);
            let file = File {
                files: &catalog,
                place: &places[0],
                source: &project.source,
                text: &text,
            };
            let read = format.read(&file);
            let kept = format.kept(&file);
            let written = format.write(&file, &[]);
            assert_eq!(read.is_ok(), kept.is_ok(), "{text}");
            let Ok(catalogs) = read else {
                assert!(written.is_err(), "{text}");
                continue;
            };
            assert_eq!(written.as_deref(), Ok(text.as_str()), "{text}");
            let same: Vec<Change> = catalogs
                .iter()
                .flat_map(|catalog| {
                    catalog.entries.iter().map(|entry| Change::Put {
                        locale: catalog.locale.clone(),
                        entry: entry.clone(),
                    })
                })
                .collect();
            assert_eq!(
                format.write(&file, &same).as_deref(),
                Ok(text.as_str()),
                "{text}"
            );
        }
    }
}

/// A lang file as one is written today: typed, with doc comments, nested
/// arrays, plurals and a text in double quotes for its apostrophe.
const MODERN: &str = r#"<?php

declare(strict_types=1);

return [
    'title' => 'Belasting :year',

    /** @link ../docs/tax.md#export */
    'export' => [
        'csv' => 'Exporteer CSV',
        'pdf_title' => 'Download belasting-:year.pdf',
    ],
    'items_count' => '{0} Geen items|{1} :count item|[2,*] :count items',
    'entry' => 'pozycja|pozycje|pozycji',
    // Reviewed: the noun agrees with the count.
    'apostrophe' => "L'importo minimo non può essere negativo.",
    'required' => 'Het :Attribute-veld is verplicht voor :ATTRIBUTE.',
];
"#;

#[test]
fn a_damaged_php_file_is_read_or_refused() {
    fuzz(
        FormatId::LaravelPhp,
        "lang/nl/a.php",
        "lang/{locale}/*.php",
        &[
            MODERN,
            include_str!("../corpus/laravel-php/laravel/app/lang/en/validation.php"),
            "<?php return ['a' => \"x\\ty\\$ \\u{e9}\", 'b' => ['c' => '{0} a|[1,*] b'], 7 => 'n'];",
        ],
    );
}

#[test]
fn a_damaged_json_file_is_read_or_refused() {
    fuzz(
        FormatId::LaravelJson,
        "lang/nl.json",
        "lang/{locale}.json",
        &[include_str!(
            "../corpus/laravel-json/laravel-lang/locales/pl/json.json"
        )],
    );
}
