//! Which files are a project's, wherever they are listed, and which of them it
//! is read by.

use std::collections::BTreeSet;
use std::iter::once;

use reef_config::Config;
use reef_formats::places;
use reef_model::Locale;
use reef_workflow::Sheet;

use super::{MEMORY_DIR, STYLE_DIR, same};

/// Directories that hold what a project is built from or into, and never a
/// catalog of its own: they are not walked.
const PASSED: &[&str] = &["node_modules", "target"];

/// Whether the files of a directory called `name` are a project's: not where it
/// starts with a dot, as `.git` and Reef's own do, and not where a tool fills it.
#[must_use]
pub fn is_walked(name: &str) -> bool {
    !name.starts_with('.') && !PASSED.contains(&name)
}

/// Every file the project of `config`, whose files are at `paths`, is read by in
/// `locales`, whether or not it is there: its catalogs in the source language and
/// in those, what each is read with, where their translations stand, and the
/// glossary, the style guides and the memory.
///
/// A host whose files are far away reads them together, and hands them over as
/// an [`Instead`](super::Instead). One that is not named here is still read, by
/// itself.
#[must_use]
pub fn read_by(config: &Config, paths: &[String], locales: &[&Locale]) -> Vec<String> {
    let source = &config.project.source;
    let mut read: BTreeSet<String> = once(config.glossary.clone()).collect();
    for locale in locales {
        read.insert(format!("{STYLE_DIR}/{locale}.md"));
        read.insert(format!("{MEMORY_DIR}/{source}-{locale}.jsonl"));
    }
    for files in &config.project.catalogs {
        let Some(format) = reef_formats::format(files.format) else {
            continue;
        };
        let found = places(&config.project, files, paths).into_iter();
        for place in found.filter(|place| same(&place.locale, source)) {
            read.extend(format.beside(&place));
            for locale in locales {
                let Some(path) = place.translated(files, locale) else {
                    continue;
                };
                let sheet = Sheet {
                    path: path.clone(),
                    locale: (*locale).clone(),
                };
                let record = sheet.sidecar(&config.states.dir).ok();
                read.extend(record.map(|record| record.as_str().to_owned()));
                read.insert(path);
            }
            read.insert(place.path);
        }
    }
    read.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::{is_walked, read_by};

    #[test]
    fn a_project_is_read_by_its_catalogs_and_what_goes_with_them() {
        let config = reef_config::read(
            "reef.toml",
            "[project]\nsource = \"en\"\nlocales = [\"nl\", \"de\"]\n\
             [[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{locale}/*.php\"\n\
             [[catalog]]\nformat = \"lunarlight\"\npath = \"door/messages/{locale}.toml\"\n\
             [[catalog]]\nformat = \"xcstrings\"\npath = \"App.xcstrings\"\n",
        );
        let config = config.unwrap();
        let paths = [
            "App.xcstrings",
            "README.md",
            "door/messages/catalog.toml",
            "door/messages/en.toml",
            "lang/de/app.php",
            "lang/en/app.php",
        ];
        let paths = paths.map(str::to_owned);
        let dutch = "nl".parse().unwrap();
        assert_eq!(
            read_by(&config, &paths, &[&dutch]),
            [
                ".reef/glossary.toml",
                ".reef/memory/en-nl.jsonl",
                ".reef/state/nl/App.xcstrings.jsonl",
                ".reef/state/nl/door/messages/nl.toml.jsonl",
                ".reef/state/nl/lang/nl/app.php.jsonl",
                ".reef/style/nl.md",
                "App.xcstrings",
                "door/messages/catalog.toml",
                "door/messages/en.toml",
                "door/messages/nl.toml",
                "lang/en/app.php",
                "lang/nl/app.php",
            ]
        );
    }

    #[test]
    fn a_directory_of_a_tool_s_is_none_of_the_project_s() {
        for name in [".git", ".reef", "node_modules", "target"] {
            assert!(!is_walked(name), "{name}");
        }
        for name in ["lang", "targets", "a.b"] {
            assert!(is_walked(name), "{name}");
        }
    }
}
