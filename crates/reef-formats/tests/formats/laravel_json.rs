use reef_formats::{Change, File, places};
use reef_model::{CatalogFiles, Entry, FormatId, Key, Message, Project, Syntax, When};

use crate::golden;

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::LaravelJson,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        namespace: None,
        front_matter: vec![],
        states: None,
    }
}

#[test]
fn real_files_are_kept() {
    golden::check(&catalog("laravel-lang/locales/{locale}/json.json"));
}

#[test]
#[ignore = "it reads a project's own files: `just corpus <directory>`"]
fn a_projects_own_files_are_kept() {
    golden::elsewhere(&[
        catalog("lang/{locale}.json"),
        catalog("Modules/*/Resources/lang/{locale}.json"),
    ]);
}

fn tag(locale: &str) -> reef_model::Locale {
    locale.parse().expect("it is a tag")
}

/// What `then` answers for `lang/nl.json`, which holds `text`.
fn file<T>(text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: tag("en"),
        locales: vec![tag("nl")],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog("lang/{locale}.json");
    let places = places(&project, &files, &["lang/nl.json".to_owned()]);
    then(&File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn format() -> &'static dyn reef_formats::Format {
    reef_formats::format(FormatId::LaravelJson).expect("it is a format")
}

fn put(key: &str, text: &str) -> Change {
    Change::Put {
        locale: tag("nl"),
        entry: Entry {
            key: Key::new(key),
            message: Message::new(Syntax::Plain, text),
            description: None,
            state: None,
            references: Vec::new(),
        },
    }
}

fn remove(key: &str) -> Change {
    Change::Remove {
        locale: tag("nl"),
        key: Key::new(key),
    }
}

fn write(text: &str, changes: &[Change]) -> Result<String, String> {
    file(text, |file| format().write(file, changes)).map_err(|error| error.to_string())
}

#[test]
fn a_key_is_the_source_text() {
    let text = r#"{"Save": "Opslaan", "Hello. Bye.": "Hoi. Doei.", "nested": {"a": "b"}, "n": 1,
        ":count file|:count files": "{0} Geen|:count bestand|:count bestanden"}"#;
    let catalogs = file(text, |file| format().read(file)).expect("it is read");
    let [catalog] = catalogs.as_slice() else {
        panic!("one catalog");
    };
    assert_eq!(
        (catalog.path.as_str(), catalog.namespace.as_ref()),
        ("lang/nl.json", None)
    );
    let keys: Vec<(&str, usize)> = catalog
        .entries
        .iter()
        .map(|entry| (entry.key.as_str(), entry.message.variants.len()))
        .collect();
    assert_eq!(
        keys,
        [
            ("Save", 1),
            ("Hello. Bye.", 1),
            (":count file|:count files", 3)
        ]
    );
    let plural = &catalog.entries[2].message.variants;
    assert_eq!(
        plural
            .iter()
            .map(|variant| &variant.when)
            .collect::<Vec<_>>(),
        [
            &vec![When::Count {
                from: Some(0),
                to: Some(0)
            }],
            &vec![When::Plural("other".to_owned())],
            &vec![When::Plural("other".to_owned())],
        ]
    );
    assert_eq!(file(text, |file| format().kept(file)), Ok(vec![]));
    assert!(file("[]", |file| format().read(file)).is_err());
}

#[test]
fn a_message_is_changed_added_and_taken_out() {
    let text = "{\n    \"Save\": \"Opslaan\",\n    \"nested\": {\"a\": \"b\"}\n}\n";
    assert_eq!(
        write(text, &[put("Save", "Bewaren"), put("Hello. Bye.", "Hoi. Doei."), remove("nested"), remove("x")]),
        // The names are in order, and stay so.
        Ok("{\n    \"Hello. Bye.\": \"Hoi. Doei.\",\n    \"Save\": \"Bewaren\",\n    \"nested\": {\"a\": \"b\"}\n}\n".to_owned())
    );
    assert_eq!(
        write(text, &[remove("Save")]),
        Ok("{\n    \"nested\": {\"a\": \"b\"}\n}\n".to_owned())
    );
    let empty = format().empty(&tag("en"), &tag("nl"));
    assert_eq!(
        write(&empty, &[put("Save", "Opslaan")]),
        Ok("{\n  \"Save\": \"Opslaan\"\n}\n".to_owned())
    );
}

#[test]
fn what_the_file_cannot_hold_is_refused() {
    let text = r#"{"nested": {"a": "b"}}"#;
    assert_eq!(
        write(text, &[put("nested", "x")]),
        Err("`nested` cannot be written: its value is no text, and is kept as it is".to_owned())
    );
    assert_eq!(
        write(text, &[put("a", "x|y")]),
        Err("`a` cannot be written: a `|` parts the plurals of a Laravel text".to_owned())
    );
    assert_eq!(
        write(
            text,
            &[Change::Remove {
                locale: tag("de"),
                key: Key::new("a"),
            }]
        ),
        Err("`a` cannot be written: it belongs in another file".to_owned())
    );
}
