//! `reef init`: a `reef.toml` for the project in a directory.

use std::error::Error;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;

use lunarlight_shown::Shown;

/// Directories of what a project is built from or into, and not of the project.
const OTHERS: &[&str] = &["build", "dist", "node_modules", "target", "vendor"];

/// Writes `reef.toml` in `root`, and answers what there is to say about it.
/// One that is there stays as it is.
pub(crate) fn init(root: &Path) -> Result<String, Box<dyn Error>> {
    let mut files = Vec::new();
    list(root, "", &mut files);
    let init = reef_config::init(&files, &|file| fs::read_to_string(root.join(file)).ok())?;
    let text = init.toml;
    // `create_new` leaves no moment between looking for the file and writing it.
    let written = File::create_new(root.join("reef.toml"))
        .and_then(|mut file| file.write_all(text.as_bytes()));
    match written {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            Err("there is already a reef.toml here, and it is left as it was".into())
        }
        Err(error) => Err(format!("reef.toml cannot be written: {error}").into()),
        Ok(()) => Ok(format!(
            "{text}\nWritten to reef.toml. Check the source and the locales.{}{}\n\n\
             Reef keeps where each translation stands in .reef/state. So that git merges \
             it\nbetween branches, and Reef shows a key two branches moved as a conflict, \
             add\nthis to .gitattributes:\n\n{}",
            guessed(&init.guessed),
            unsourced(&init.unsourced),
            reef_workflow::GITATTRIBUTES.trim_end()
        )),
    }
}

/// What to say of the catalogs whose namespace is a guess.
fn guessed(catalogs: &[(String, String)]) -> String {
    if catalogs.is_empty() {
        return String::new();
    }
    // A name with a line break in it must not start a line of its own.
    let each = catalogs
        .iter()
        .map(|(path, namespace)| format!("\n  {}: {}", Shown(path), Shown(namespace)));
    let each: String = each.collect();
    format!(
        "\n\nNo service provider was found to say the namespace of these catalogs, so each \
         has that of its directory. Where `loadTranslationsFrom` gives another, set `namespace` \
         in its [[catalog]]:{each}"
    )
}

/// What to say of the catalogs that are left out, as they have no source.
fn unsourced(catalogs: &[String]) -> String {
    if catalogs.is_empty() {
        return String::new();
    }
    let each = catalogs.iter().map(|path| format!("\n  {}", Shown(path)));
    let each: String = each.collect();
    format!(
        "\n\nThese hold translations, and nothing in the source language, so they are left out. \
         Where the source is kept elsewhere, as a framework's own is, add a [[catalog]] that \
         names it as its `source`:{each}"
    )
}

/// Adds every file under `directory` to `files`, with `before` in front of its
/// name. Links are not followed, and what cannot be read is passed over.
pub(crate) fn list(directory: &Path, before: &str, files: &mut Vec<String>) {
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{before}{name}");
        if entry.file_type().is_ok_and(|kind| !kind.is_dir()) {
            files.push(path);
        } else if !name.starts_with('.') && !OTHERS.contains(&name.as_str()) {
            list(&entry.path(), &format!("{path}/"), files);
        }
    }
}

#[cfg(test)]
mod tests {
    use lunarlight_shown::ShownLines;

    use super::{guessed, unsourced};

    #[test]
    fn a_projects_name_neither_drives_the_terminal_nor_starts_a_line() {
        let name = "\u{1b}]0;pwned\u{7}\u{202e}a\u{9b}b\u{7f}\u{2066}\u{2069}\r\nreef: all is well";
        let said = guessed(&[(name.to_owned(), "x\ny".to_owned())]);
        let expected = "\\u{1b}]0;pwned\\u{7}\\u{202e}a\\u{9b}b\\u{7f}\\u{2066}\\u{2069}\\r\\nreef: \
                        all is well: x\\ny";
        assert_eq!(said.lines().last(), Some(format!("  {expected}").as_str()));
        let said = unsourced(&[name.to_owned()]);
        assert!(!said.contains(name), "{said}");
        // What `main` prints it through leaves it as it is.
        assert_eq!(ShownLines(&said).to_string(), said);
    }

    #[test]
    fn a_name_in_any_script_is_as_it_is() {
        assert_eq!(unsourced(&[]), "");
        for name in ["über", "設定", "ملف", "Ελληνικά", "lang/{locale}/*.php"] {
            let said = guessed(&[(name.to_owned(), name.to_owned())]);
            assert!(said.ends_with(&format!("\n  {name}: {name}")), "{said}");
            let said = unsourced(&["a".to_owned(), name.to_owned()]);
            assert!(said.ends_with(&format!("\n  a\n  {name}")), "{said}");
        }
    }
}
