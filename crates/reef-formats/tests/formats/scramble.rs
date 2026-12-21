//! Every reader, given its golden files changed at random: it never ends the
//! process, and what it reads it writes back unchanged.

// The golden files are read from disk.
#![expect(clippy::disallowed_methods, reason = "a test reads its own files")]

use std::fs;
use std::path::{Path, PathBuf};

use reef_formats::{Change, Error, File, places};
use reef_model::{CatalogFiles, FormatId, Project, Syntax};

/// How many changed texts each file gives.
const TRIES: usize = 48;

/// Files longer than this say no more, and take longer.
const LONGEST: usize = 48 * 1024;

/// What is put into a text: the signs each format gives meaning to.
const SIGNS: [&str; 26] = [
    "<",
    ">",
    "&",
    "\"",
    "'",
    "\\",
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    ";",
    "=",
    "/*",
    "*/",
    "//",
    "\n",
    "@",
    "?",
    "]]>",
    "<![CDATA[",
    "&amp;",
    "&#0;",
    "é😀",
    "\u{0}",
];

/// A small generator, so that every run tries the same texts.
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(end.max(1)).expect("it fits")).expect("it fits")
    }
}

/// One test for each, so that they run side by side.
const PARTS: usize = 6;

#[test]
fn a_scrambled_file_is_read_or_refused() {
    part(0);
}

#[test]
fn a_scrambled_file_is_read_or_refused_2() {
    part(1);
}

#[test]
fn a_scrambled_file_is_read_or_refused_3() {
    part(2);
}

#[test]
fn a_scrambled_file_is_read_or_refused_4() {
    part(3);
}

#[test]
fn a_scrambled_file_is_read_or_refused_5() {
    part(4);
}

#[test]
fn a_scrambled_file_is_read_or_refused_6() {
    part(5);
}

/// Scrambles the files of each format that is this part's.
fn part(part: usize) {
    for (format, _) in reef_formats::FORMATS.iter().skip(part).step_by(PARTS) {
        let name = serde_json::to_value(format).expect("a format has a name");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/corpus")
            .join(name.as_str().expect("it is a string"));
        let mut files = Vec::new();
        list(&root, &mut files);
        for path in files {
            let text = fs::read_to_string(&path).expect("it is text");
            if text.len() <= LONGEST {
                scramble(*format, &text, &path.display().to_string());
            }
        }
    }
}

fn list(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).expect("the directory is there") {
        let path = entry.expect("it can be read").path();
        if path.is_dir() {
            list(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn scramble(format: FormatId, text: &str, path: &str) {
    let reader = reef_formats::format(format).expect("it is a format");
    let catalog = CatalogFiles {
        format,
        path: "*".to_owned(),
        source: None,
        syntax: Syntax::Plain,
        states: None,
        front_matter: vec![],
        namespace: None,
    };
    let project = Project {
        source: "en".parse().expect("it is a tag"),
        locales: vec![],
        catalogs: vec![],
        roots: vec![],
    };
    let places = places(&project, &catalog, &["file".to_owned()]);
    let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ text.len() as u64);
    for _ in 0..TRIES {
        let scrambled = change(text, &mut random);
        let file = File {
            files: &catalog,
            place: &places[0],
            source: &project.source,
            text: &scrambled,
        };
        let read = reader.read(&file);
        let written = reader.write(&file, &[]);
        let Ok(catalogs) = read else {
            continue;
        };
        if written == Err(Error::ReadOnly) {
            continue;
        }
        assert_eq!(
            written.as_deref(),
            Ok(scrambled.as_str()),
            "{path}: {scrambled:?}"
        );
        let same: Vec<Change> = catalogs
            .iter()
            .flat_map(|catalog| {
                catalog.entries.iter().map(|entry| Change::Put {
                    locale: catalog.locale.clone(),
                    entry: entry.clone(),
                })
            })
            .collect();
        let written = reader.write(&file, &same);
        assert_eq!(
            written.as_deref(),
            Ok(scrambled.as_str()),
            "{path}: {scrambled:?}"
        );
    }
}

/// `text` with a few things cut, put in or repeated.
fn change(text: &str, random: &mut Random) -> String {
    let mut text = text.to_owned();
    for _ in 0..=random.below(3) {
        let boundaries: Vec<usize> = text
            .char_indices()
            .map(|(at, _)| at)
            .chain([text.len()])
            .collect();
        let first = random.below(boundaries.len());
        let at = boundaries[first];
        // Up to eight characters, or sixty-four when they are repeated.
        let till = |most: usize| boundaries[(first + most).min(boundaries.len() - 1)];
        match random.below(4) {
            0 => text.insert_str(at, SIGNS[random.below(SIGNS.len())]),
            1 => text.replace_range(at..till(random.below(8)), ""),
            2 => {
                let part = text[at..till(random.below(64))].to_owned();
                text.insert_str(at, &part);
            }
            _ => text.truncate(at),
        }
    }
    text
}
