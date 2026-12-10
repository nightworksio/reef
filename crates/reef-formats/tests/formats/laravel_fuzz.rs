//! Laravel's files, damaged at random many times over: a reader never ends the
//! process, and what it reads it writes back as it was.
//!
//! The rounds are few, so the suite stays quick. Set `REEF_FUZZ_ROUNDS` (and
//! `REEF_FUZZ_SEED`) when the tests are built to run longer.

use reef_formats::{Change, File, places};
use reef_model::{CatalogFiles, FormatId, Project, Syntax};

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

/// A small, fixed source of numbers, so that a failure is found again.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(bound.max(1)).expect("it fits")).expect("it fits")
    }
}

fn rounds() -> usize {
    option_env!("REEF_FUZZ_ROUNDS").map_or(200, |rounds| rounds.parse().expect("a number"))
}

fn seed() -> u64 {
    option_env!("REEF_FUZZ_SEED").map_or(0x1a7a_7e1a_7a7e_1a7a, |seed| {
        seed.parse().expect("a number")
    })
}

/// `text` with up to four pieces cut out, put in or written twice.
fn damage(text: &str, random: &mut Random) -> String {
    let mut text = text.to_owned();
    for _ in 0..=random.below(4) {
        let starts: Vec<usize> = text
            .char_indices()
            .map(|(at, _)| at)
            .chain([text.len()])
            .collect();
        let at = starts[random.below(starts.len())];
        let end = starts
            .iter()
            .copied()
            .filter(|end| *end >= at)
            .nth(random.below(64))
            .unwrap_or(text.len());
        match random.below(3) {
            0 => text.replace_range(at..end, ""),
            1 => text.insert_str(at, PIECES[random.below(PIECES.len())]),
            _ => {
                let twice = text[at..end].to_owned();
                text.insert_str(at, &twice);
            }
        }
    }
    text
}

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
    let mut random = Random(seed());
    for seed in seeds {
        for _ in 0..rounds() {
            let text = damage(seed, &mut random);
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
