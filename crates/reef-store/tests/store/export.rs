//! The store's messages, written into a catalog's file.

use std::collections::BTreeMap;

use reef_model::{Entry, Key};
use reef_store::{CatalogFile, Stored, catalogs, export};
use reef_workflow::Kept;

use crate::rig::of;
use crate::{held, locale, standing};

/// A project translated into Dutch, whose one catalog is of `format`, at
/// `path`.
fn project(format: &str, path: &str) -> reef_config::Config {
    let text = format!(
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
         [[catalog]]\nformat = \"{format}\"\npath = \"{path}\"\n"
    );
    reef_config::read("reef.toml", &text).unwrap()
}

/// Its Dutch, beside its English, which is at `source`.
fn dutch<'c>(config: &'c reef_config::Config, source: &str) -> CatalogFile<'c> {
    let mut found = catalogs(config, &[source.to_owned()]);
    let file = found.remove(0).translations.remove(0);
    assert_eq!(file.sheet.locale, locale("nl"));
    file
}

type Entries = BTreeMap<Key, Entry>;

/// What `text` reads as, and what it is exported as from `stored`, of which
/// nothing is recorded.
fn exported(
    project: &(reef_config::Config, &str),
    text: &str,
    stored: impl FnOnce(Stored) -> Stored,
) -> (Entries, Result<String, reef_formats::Error>) {
    recorded(project, text, &Kept::default(), stored)
}

/// The same, where the store has a `record` of it.
fn recorded(
    (config, source): &(reef_config::Config, &str),
    text: &str,
    record: &Kept,
    stored: impl FnOnce(Stored) -> Stored,
) -> (Entries, Result<String, reef_formats::Error>) {
    let file = dutch(config, source);
    let entries = file.read(text).unwrap();
    let messages = entries.iter();
    let messages = messages.map(|(key, entry)| (key.clone(), reef_store::Held::of(entry)));
    let stored = stored(Stored {
        messages: messages.collect(),
    });
    let english = Stored {
        messages: BTreeMap::from([(Key::new("Thanks"), held("Thanks"))]),
    };
    let out = export(config, &file, text, (&stored, record), &english);
    (entries, out)
}

const JSON: &str = "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Dag\"\n}\n";

#[test]
fn a_file_that_says_what_the_store_holds_is_the_same_bytes() {
    let project = (
        project("laravel-json", "lang/{locale}.json"),
        "lang/en.json",
    );
    let (_, out) = exported(&project, JSON, |stored| stored);
    assert_eq!(out.unwrap(), JSON);
}

#[test]
fn only_what_the_store_holds_otherwise_is_written() {
    let project = (
        project("laravel-json", "lang/{locale}.json"),
        "lang/en.json",
    );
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
    let project = (project("po", "po/{locale}.po"), "po/en.po");
    let (entries, out) = exported(&project, po, |mut stored| {
        for held in stored.messages.values_mut() {
            *held = crate::held("Hoi");
        }
        stored
    });
    let entry = &entries[&Key::new("Hello")];
    assert!(
        entry.state.is_some() && !entry.references.is_empty(),
        "{entry:?}"
    );
    let out = out.unwrap();
    assert!(out.contains("#: src/a.c:3\n#, fuzzy\n"), "{out}");
    assert!(out.contains("msgstr \"Hoi\""), "{out}");
}

/// A PO file whose Dutch of `Hello` is `text`, after `flags`.
fn po(flags: &str, text: &str) -> String {
    format!(
        "msgid \"\"\nmsgstr \"\"\n\"Language: nl\\n\"\n\n{flags}msgid \"Hello\"\nmsgstr \"{text}\"\n"
    )
}

#[test]
fn a_file_says_of_a_text_what_is_recorded_of_it_and_of_no_other() {
    const FUZZY: &str = "#, fuzzy\n";
    let project = (project("po", "po/{locale}.po"), "po/en.po");
    let record = |text: &str, state: &str| Kept {
        standings: BTreeMap::from([(Key::new("Hello"), of(text, standing(state, 1)))]),
        ..Kept::default()
    };
    for (there, record, now, flags) in [
        // An approved text gives its approval to no other.
        ("", Kept::default(), "Hoi", FUZZY),
        ("", record("Hallo", "approved"), "Hoi", FUZZY),
        ("", record("Hoi", "machine"), "Hoi", FUZZY),
        // One that is approved says so, where the file did not.
        (FUZZY, record("Hoi", "approved"), "Hoi", ""),
        // The text is the same, and where it stands moved.
        (FUZZY, record("Hallo", "approved"), "Hallo", ""),
        ("", record("Hallo", "machine"), "Hallo", FUZZY),
        // The file alone knows of a text nothing is recorded of.
        ("", Kept::default(), "Hallo", ""),
        (FUZZY, Kept::default(), "Hallo", FUZZY),
        ("", record("Hoi", "machine"), "Hallo", ""),
    ] {
        let (_, out) = recorded(&project, &po(there, "Hallo"), &record, |mut stored| {
            stored.messages.insert(Key::new("Hello"), held(now));
            stored
        });
        assert_eq!(out.unwrap(), po(flags, now), "{there:?} {record:?}");
    }
    // Nor is a text new in the file taken for a finished one.
    let (_, out) = exported(&project, &po("", "Hallo"), |mut stored| {
        stored.messages.insert(Key::new("Thanks"), held("Bedankt"));
        stored
    });
    let out = out.unwrap();
    assert!(out.starts_with(&po("", "Hallo")), "{out}");
    assert!(out.contains("fuzzy\nmsgid \"Thanks\""), "{out}");
}

#[test]
fn a_description_the_store_holds_otherwise_is_written() {
    let project = (
        project("xcstrings", "App/Localizable.xcstrings"),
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

const XLIFF: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file original="app" source-language="en" target-language="nl" datatype="plaintext">
    <body>
      <trans-unit id="Hello">
        <source>Hello</source>
        <target>Hallo</target>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;

#[test]
fn a_file_silent_on_a_text_is_told_what_is_recorded_of_it() {
    let project = (project("xliff", "l10n/{locale}.xlf"), "l10n/en.xlf");
    let (_, out) = exported(&project, XLIFF, |stored| stored);
    assert_eq!(out.unwrap(), XLIFF);
    let machine = Kept {
        standings: BTreeMap::from([(Key::new("Hello"), of("Hallo", standing("machine", 1)))]),
        ..Kept::default()
    };
    let (_, out) = recorded(&project, XLIFF, &machine, |stored| stored);
    let out = out.unwrap();
    assert!(
        out.contains("<target state=\"translated\">Hallo<"),
        "{out}"
    );
    // Said once, it is the same bytes.
    let (_, again) = recorded(&project, &out, &machine, |stored| stored);
    assert_eq!(again.unwrap(), out);
}

#[test]
fn a_new_message_comes_with_its_source_where_the_file_keeps_one() {
    let project = (project("xliff", "l10n/{locale}.xlf"), "l10n/en.xlf");
    let (_, out) = exported(&project, XLIFF, |mut stored| {
        stored.messages.insert(Key::new("Thanks"), held("Bedankt"));
        stored
    });
    let out = out.unwrap();
    assert!(out.contains("<source>Thanks</source>"), "{out}");
    assert!(out.contains(">Bedankt</target>"), "{out}");
}

#[test]
fn a_file_not_in_its_format_is_not_exported() {
    let config = project("laravel-json", "lang/{locale}.json");
    let file = dutch(&config, "lang/en.json");
    let nothing = Stored::default();
    assert!(export(&config, &file, "{", (&nothing, &Kept::default()), &nothing).is_err());
}

#[test]
fn a_catalog_two_sources_lead_to_is_read_once_and_a_language_without_a_place_is_said() {
    let text = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
                [[catalog]]\nformat = \"icu-json\"\npath = \"{locale}.json\"\nsource = \"base/*.json\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let paths = ["base/a.json", "base/b.json"].map(str::to_owned);
    let found: Vec<(usize, usize)> = catalogs(&config, &paths)
        .iter()
        .map(|family| (family.translations.len(), family.placeless.len()))
        .collect();
    assert_eq!(found, [(1, 0), (0, 0)]);
}
