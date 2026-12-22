//! Damaged files, many of them, made from real ones: a reader never panics,
//! and what it reads is written back as it was.
//!
//! The rounds are few, so the suite stays quick. Build with
//! `REEF_FUZZ_ROUNDS=100000` (and another `REEF_FUZZ_SEED`) to run longer.

use reef_formats::{Change, File, places};
use reef_model::{CatalogFiles, FormatId, Locale, Project, Syntax};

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

/// A small, fixed source of numbers, so that a failure is found again.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        // xorshift64
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % bound.max(1) as u64).expect("it fits")
    }
}

fn rounds() -> usize {
    option_env!("REEF_FUZZ_ROUNDS").map_or(150, |rounds| rounds.parse().expect("a number"))
}

fn seed() -> u64 {
    option_env!("REEF_FUZZ_SEED").map_or(0x5eed_5eed_5eed_5eed, |seed| {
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
