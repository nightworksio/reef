//! Every reader, given its golden files changed at random: it never ends the
//! process, and what it reads it writes back unchanged.

use std::path::Path;

use lunarlight_testkit::golden::Golden;
use lunarlight_testkit::mutate::Mutator;
use reef_formats::{Change, Error, File, places};
use reef_model::{CatalogFiles, FormatId, Project, Syntax};

/// How many damaged copies each file gives.
const ROUNDS: u64 = 48;

/// Files longer than this say no more, and take longer.
const LONGEST: usize = 48 * 1024;

/// The seed of the copies, so that every run tries the same ones.
const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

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
    let mutator = Mutator::new(SEED).rounds(ROUNDS).longest(LONGEST).text();
    for (format, _) in reef_formats::FORMATS.iter().skip(part).step_by(PARTS) {
        let name = serde_json::to_value(format).expect("a format has a name");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/corpus")
            .join(name.as_str().expect("it is a string"));
        let golden = Golden::new(root).fixtures().expect("it has golden files");
        let files = golden.iter().map(|file| (file.name(), file.bytes()));
        let kept = mutator.check(files, |bytes| {
            let text = str::from_utf8(bytes).expect("a copy of a text is a text");
            kept(*format, text)
        });
        assert!(kept.is_ok(), "{format:?}: {}", kept.expect_err("it failed"));
    }
}

/// Whether `text`, where the reader of `format` takes it, is written back as it
/// is: with no change, and with each of its messages as it was.
fn kept(format: FormatId, text: &str) -> Result<(), String> {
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
    let file = File {
        files: &catalog,
        place: &places[0],
        source: &project.source,
        text,
    };
    let Ok(catalogs) = reader.read(&file) else {
        return Ok(());
    };
    let same: Vec<Change> = catalogs
        .iter()
        .flat_map(|catalog| {
            catalog.entries.iter().map(|entry| Change::Put {
                locale: catalog.locale.clone(),
                entry: entry.clone(),
            })
        })
        .collect();
    for changes in [&[][..], &same] {
        match reader.write(&file, changes) {
            Err(Error::ReadOnly) => return Ok(()),
            Err(error) => return Err(format!("it was read, but not written: {error}")),
            Ok(written) if written != text => {
                return Err(format!("{text:?} was written as {written:?}"));
            }
            Ok(_) => {}
        }
    }
    Ok(())
}
