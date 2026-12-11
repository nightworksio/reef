//! Files made to take very long: each opens something many times, so that a
//! reader that looks for what closes it, or for where its line starts, from
//! each of them takes the square of the file's length. Reading one that way
//! would take longer than a test may.

use reef_formats::Change;
use reef_model::FormatId;

use crate::content::{catalog, entry, file, language, put, read};

/// Reads the file, and writes it with nothing changed.
fn pass(format: FormatId, path: &str, pattern: &str, text: &str) -> usize {
    let mut files = catalog(format, pattern);
    files.front_matter = vec!["title".to_owned(), "a.b".to_owned()];
    file(&files, path, text, |format, file| {
        let found = format.read(file).map_or(0, |catalogs| {
            catalogs.iter().map(|catalog| catalog.entries.len()).sum()
        });
        if let Ok(written) = format.write(file, &[]) {
            assert!(written == text, "an unchanged file is written otherwise");
        }
        let kept = format.kept(file).map_or(0, |kept| kept.len());
        found + kept
    })
}

#[test]
fn a_template_that_opens_much_and_closes_nothing() {
    for piece in ["{{", "@a("] {
        let text = piece.repeat(1_000_000 / piece.len());
        pass(FormatId::Email, "nl.txt", "{locale}.txt", &text);
        let text = format!("<mjml><mj-text>{text}</mj-text></mjml>");
        pass(FormatId::Email, "nl.mjml", "{locale}.mjml", &text);
    }
}

#[test]
fn a_document_whose_blocks_are_on_one_line() {
    let blocks = 20_000;
    let text = format!("<mjml>{}</mjml>", "<mj-text>a b</mj-text>".repeat(blocks));
    assert_eq!(
        pass(FormatId::Email, "nl.mjml", "{locale}.mjml", &text),
        blocks
    );
    // Each is written where it is, and says how far into its line that is.
    let files = catalog(FormatId::Email, "{locale}.mjml");
    let locale = language(&files, "nl.mjml");
    let changes: Vec<Change> = (1..=blocks)
        .map(|at| Change::Put {
            locale: locale.clone(),
            entry: entry(&at.to_string(), "c"),
        })
        .collect();
    let written = file(&files, "nl.mjml", &text, |format, file| {
        format.write(file, &changes)
    });
    assert_eq!(written, Ok(text.replace("a b", "c")));
}

#[test]
fn a_lang_file_with_much_that_is_kept() {
    let count = 100_000;
    let text = format!("<?php return [{}];", "1,\n".repeat(count));
    let path = "lang/nl/a.php";
    assert_eq!(
        pass(FormatId::LaravelPhp, path, "lang/{locale}/*.php", &text),
        count
    );
}

#[test]
fn a_document_that_gives_every_block_a_long_key() {
    // A name this long is none, and the blocks are numbered.
    let long = "a".repeat(201);
    let files = catalog(FormatId::Markdown, "{locale}.md");
    let keys = |id: &str| -> Vec<String> {
        let found = read(&files, "nl.md", &format!("# T {{#{id}}}\n\nb\n"));
        found.into_iter().map(|(key, _)| key).collect()
    };
    assert_eq!(keys(&long), ["1", "1.1"]);
    let longest = "a".repeat(200);
    assert_eq!(
        keys(&longest),
        [format!("#{longest}"), format!("#{longest}.1")]
    );
}

#[test]
fn a_text_far_into_its_line_starts_no_line_that_far() {
    let files = catalog(FormatId::Email, "{locale}.txt");
    for (before, indent) in [(1, 1), (199, 199), (200, 200), (201, 200), (5_000, 200)] {
        let (before, indent) = (" ".repeat(before), " ".repeat(indent));
        let written = put(&files, "nl.txt", &format!("{before}a"), &[("1", "b\nc")]);
        assert_eq!(written, Ok(format!("{before}b\n{indent}c")));
    }
}
