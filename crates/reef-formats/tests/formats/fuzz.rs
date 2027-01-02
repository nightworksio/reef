//! Damaged files, many of them, made from real ones: a reader never panics,
//! and what it reads is written back as it was.
//!
//! The rounds are few, so the suite stays quick. `just fuzz` runs for as long as
//! it is told, by other rounds and seeds (`REEF_FUZZ_ROUNDS`, `REEF_FUZZ_SEED`).

use reef_formats::{Change, File, places};
use reef_model::{CatalogFiles, FormatId, Locale, Project, Syntax};

use crate::damage::{Random, damage, rounds};

/// What is put into a file: what each format's syntax is made of.
const PIECES: [&str; 40] = [
    "\"",
    "\\",
    "\\n",
    "\\x4",
    "\\777",
    "#",
    "#~ ",
    "#, fuzzy\n",
    "#. ",
    "#: a:1\n",
    "#| ",
    "msgctxt ",
    "msgid ",
    "msgid_plural ",
    "msgstr ",
    "msgstr[2] ",
    "\n",
    "\r\n",
    " ",
    "é",
    "<",
    ">",
    "/>",
    "</",
    "&",
    "&amp;",
    "&#",
    "&#x0;",
    ";",
    "=",
    "'",
    "<![CDATA[",
    "]]>",
    "<!--",
    "-->",
    "<?x?>",
    "<!DOCTYPE x>",
    "<source>",
    "<target state=\"final\">",
    "<note>",
];

fn fuzz(format: FormatId, path: &str, pattern: &str, seeds: &[&str]) {
    let format_id = format;
    let format = reef_formats::format(format).expect("it is a format");
    let project = Project {
        source: "en".parse().expect("it is a tag"),
        locales: vec!["nl".parse().expect("it is a tag")],
        catalogs: vec![],
        roots: vec![],
    };
    let catalog = CatalogFiles {
        format: format_id,
        path: pattern.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        states: None,
        front_matter: vec![],
        namespace: None,
    };
    let places = places(&project, &catalog, &[path.to_owned()]);
    let mut random = Random::from(0x5eed_5eed_5eed_5eed);
    for seed in seeds {
        for _ in 0..rounds(150) {
            let text = damage(seed, &PIECES, &mut random);
            let file = File {
                files: &catalog,
                place: &places[0],
                source: &project.source,
                text: &text,
            };
            let read = format.read(&file);
            let written = format.write(&file, &[]);
            let Ok(catalogs) = read else { continue };
            assert_eq!(written.as_deref(), Ok(text.as_str()), "{text}");
            let same: Vec<Change> = catalogs
                .iter()
                .flat_map(|catalog| {
                    let locale: &Locale = &catalog.locale;
                    catalog.entries.iter().take(4).map(|entry| Change::Put {
                        locale: locale.clone(),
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

#[test]
fn a_damaged_po_file_is_read_or_refused() {
    fuzz(
        FormatId::Po,
        "nl.po",
        "{locale}.po",
        &[
            include_str!("../corpus/po/django-humanize/locale/nl/LC_MESSAGES/django.po"),
            include_str!("../corpus/po/django-humanize/locale/ar/LC_MESSAGES/django.po"),
        ],
    );
}

#[test]
fn a_damaged_xliff_file_is_read_or_refused() {
    fuzz(
        FormatId::Xliff,
        "nl.xlf",
        "{locale}.xlf",
        &[
            include_str!("../corpus/xliff/symfony-demo/translations/messages+intl-icu.nl.xlf"),
            include_str!("../corpus/xliff/symfony-translation/Tests/Fixtures/resources-2.0.xlf"),
            include_str!(
                "../corpus/xliff/symfony-translation/Tests/Fixtures/resources-2.0-multi-segment-unit.xlf"
            ),
            include_str!("../corpus/xliff/symfony-translation/Tests/Fixtures/withnote.xlf"),
        ],
    );
}
