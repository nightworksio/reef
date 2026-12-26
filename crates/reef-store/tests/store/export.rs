//! The store's messages, written into a catalog's file.

use reef_formats::{File, Format, Place, format, places};
use reef_model::{Catalog, Key};
use reef_store::{Stored, export};

use crate::{held, locale};

/// The project of one catalog of `format`, at `path`, and the file of
/// Dutch at `file`.
fn project(format: &str, path: &str, file: &str) -> (reef_config::Config, Place) {
    let text = format!(
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
         [[catalog]]\nformat = \"{format}\"\npath = \"{path}\"\n"
    );
    let config = reef_config::read("reef.toml", &text).unwrap();
    let place = places(
        &config.project,
        &config.project.catalogs[0],
        &[file.to_owned()],
    );
    (config, place.into_iter().next().expect("the file's place"))
}

/// What `text` reads as, and what it is exported as from `stored`.
fn exported(
    (config, place): &(reef_config::Config, Place),
    text: &str,
    stored: impl FnOnce(Stored) -> Stored,
) -> (Catalog, Result<String, reef_formats::Error>) {
    let files = &config.project.catalogs[0];
    let format: &dyn Format = format(files.format).unwrap();
    let file = File {
        files,
        place,
        source: &config.project.source,
        text,
    };
    let mut catalogs = format.read(&file).unwrap().into_iter();
    let dutch = catalogs.find(|catalog| catalog.locale == locale("nl"));
    let catalog = dutch.expect("the file's Dutch");
    let stored = stored(Stored::of(&catalog));
    let out = export(format, &file, &locale("nl"), &stored);
    (catalog, out)
}

const JSON: &str = "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Dag\"\n}\n";

#[test]
fn a_file_that_says_what_the_store_holds_is_the_same_bytes() {
    let project = project("laravel-json", "lang/{locale}.json", "lang/nl.json");
    let (_, out) = exported(&project, JSON, |stored| stored);
    assert_eq!(out.unwrap(), JSON);
}

#[test]
fn only_what_the_store_holds_otherwise_is_written() {
    let project = project("laravel-json", "lang/{locale}.json", "lang/nl.json");
    let (_, out) = exported(&project, JSON, |mut stored| {
        stored.messages.insert(Key::new("Hello"), held("Hoi"));
        stored.messages.remove(&Key::new("Bye"));
        stored.messages.insert(Key::new("Thanks"), held("Bedankt"));
        stored
    });
    let out = out.unwrap();
    assert!(out.contains("\"Hello\": \"Hoi\""), "{out}");
    assert!(!out.contains("Bye"), "{out}");
    assert!(out.contains("\"Thanks\": \"Bedankt\""), "{out}");
}

#[test]
fn a_message_keeps_the_state_and_the_references_its_file_gives_it() {
    let po = "msgid \"\"\nmsgstr \"\"\n\"Language: nl\\n\"\n\n\
              #: src/a.c:3\n#, fuzzy\nmsgid \"Hello\"\nmsgstr \"Hallo\"\n";
    let project = project("po", "po/{locale}.po", "po/nl.po");
    let (catalog, out) = exported(&project, po, |mut stored| {
        for held in stored.messages.values_mut() {
            *held = crate::held("Hoi");
        }
        stored
    });
    let entry = &catalog.entries[0];
    assert!(
        entry.state.is_some() && !entry.references.is_empty(),
        "{entry:?}"
    );
    let out = out.unwrap();
    assert!(out.contains("#: src/a.c:3\n#, fuzzy\n"), "{out}");
    assert!(out.contains("msgstr \"Hoi\""), "{out}");
}

#[test]
fn a_description_the_store_holds_otherwise_is_written() {
    let project = project(
        "xcstrings",
        "App/Localizable.xcstrings",
        "App/Localizable.xcstrings",
    );
    let strings = r#"{
  "sourceLanguage" : "en",
  "strings" : {
    "Open" : {
      "comment" : "A button",
      "localizations" : {
        "nl" : {
          "stringUnit" : {
            "state" : "translated",
            "value" : "Openen"
          }
        }
      }
    }
  },
  "version" : "1.0"
}
"#;
    let (_, out) = exported(&project, strings, |mut stored| {
        for held in stored.messages.values_mut() {
            held.description = Some("A menu".to_owned());
        }
        stored
    });
    assert_eq!(out.unwrap(), strings.replace("A button", "A menu"));
}

#[test]
fn a_file_not_in_its_format_is_not_exported() {
    let (config, place) = project("laravel-json", "lang/{locale}.json", "lang/nl.json");
    let files = &config.project.catalogs[0];
    let file = File {
        files,
        place: &place,
        source: &config.project.source,
        text: "{",
    };
    let format = format(files.format).unwrap();
    assert!(export(format, &file, &locale("nl"), &Stored::default()).is_err());
}
