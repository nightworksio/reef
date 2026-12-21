use reef_formats::{Change, Error, File, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, Syntax, Variant, When,
};

use crate::golden;

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::Arb,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Icu,
        states: None,
        front_matter: vec![],
        namespace: None,
    }
}

fn dutch() -> Locale {
    "nl".parse().expect("it is a tag")
}

fn file<T>(text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: "en".parse().expect("it is a tag"),
        locales: vec![dutch()],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog("lib/l10n/app_{locale}.arb");
    let places = places(&project, &files, &["lib/l10n/app_nl.arb".to_owned()]);
    then(&File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn write(text: &str, changes: &[Change]) -> Result<String, Error> {
    let format = reef_formats::format(FormatId::Arb).expect("it is a format");
    file(text, |file| format.write(file, changes))
}

fn entry(key: &str, text: &str, description: Option<&str>) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message::new(Syntax::Icu, text),
        description: description.map(str::to_owned),
        state: None,
        references: Vec::new(),
    }
}

fn put(entry: Entry) -> Change {
    Change::Put {
        locale: dutch(),
        entry,
    }
}

fn remove(key: &str) -> Change {
    Change::Remove {
        locale: dutch(),
        key: Key::new(key),
    }
}

const FILE: &str = r#"{
  "@@locale": "nl",
  "hello": "Hallo {name}",
  "@hello": {
    "description": "A greeting.",
    "placeholders": {
      "name": {}
    }
  },
  "bye": "Doei",
  "@orphan": {
    "description": "Nothing has this name."
  },
  "count": 3
}
"#;

#[test]
fn real_files_are_kept() {
    golden::check(&catalog("**/l10n/{locale}.arb"));
    golden::check(&catalog("**/l10n/*_{locale}.arb"));
}

#[test]
fn metadata_is_the_description() {
    let format = reef_formats::format(FormatId::Arb).expect("it is a format");
    assert_eq!(
        file(FILE, |file| format.read(file)),
        Ok(vec![Catalog {
            path: "lib/l10n/app_nl.arb".to_owned(),
            locale: dutch(),
            namespace: None,
            entries: vec![
                entry("hello", "Hallo {name}", Some("A greeting.")),
                entry("bye", "Doei", None),
            ],
        }])
    );
}

#[test]
fn a_description_comes_and_goes_with_its_message() {
    let added = write(FILE, &[put(entry("new", "Nieuw", Some("New.")))]).expect("it is written");
    assert_eq!(
        added,
        FILE.replace(
            "  \"count\": 3\n",
            "  \"count\": 3,\n  \"new\": \"Nieuw\",\n  \"@new\": {\n    \"description\": \"New.\"\n  }\n"
        )
    );
    assert_eq!(write(&added, &[remove("new")]), Ok(FILE.to_owned()));
    assert_eq!(
        write(FILE, &[remove("hello"), remove("none")]),
        Ok(FILE.replace(
            "  \"hello\": \"Hallo {name}\",\n  \"@hello\": {\n    \"description\": \"A greeting.\",\n    \"placeholders\": {\n      \"name\": {}\n    }\n  },\n",
            ""
        ))
    );
    assert_eq!(
        write(FILE, &[put(entry("hello", "Hoi {name}", None))]),
        Ok(FILE
            .replace("Hallo {name}", "Hoi {name}")
            .replace("    \"description\": \"A greeting.\",\n", ""))
    );
    assert_eq!(
        write(FILE, &[put(entry("bye", "Dag", Some("Leaving.")))]),
        Ok(FILE.replace("Doei", "Dag").replace(
            "  \"count\": 3\n",
            "  \"count\": 3,\n  \"@bye\": {\n    \"description\": \"Leaving.\"\n  }\n"
        ))
    );
}

#[test]
fn a_new_file_takes_messages() {
    let format = reef_formats::format(FormatId::Arb).expect("it is a format");
    let empty = format.empty(&dutch(), &"pt-BR".parse().expect("it is a tag"));
    assert_eq!(empty, "{\n  \"@@locale\": \"pt_BR\"\n}\n");
    // Only a document starts as its source.
    let brazilian = "pt-BR".parse().expect("it is a tag");
    assert_eq!(file(FILE, |file| format.start(file, &brazilian)), empty);
    assert_eq!(
        write(&empty, &[put(entry("a", "b", None))]),
        Ok("{\n  \"@@locale\": \"pt_BR\",\n  \"a\": \"b\"\n}\n".to_owned())
    );
}

#[test]
fn what_the_file_cannot_hold_is_refused() {
    let refused = |change: Change| {
        write(FILE, &[change])
            .expect_err("it is refused")
            .to_string()
    };
    let mut plural = entry("bye", "x", None);
    plural.message.variants.push(Variant {
        when: vec![],
        text: "y".to_owned(),
    });
    let mut when = entry("bye", "x", None);
    when.message.variants[0].when = vec![When::Plural("one".to_owned())];
    for (change, error) in [
        (
            put(entry("@@locale", "x", None)),
            "`@@locale` cannot be written: a name that starts with `@` is not a message",
        ),
        (
            put(plural),
            "`bye` cannot be written: an ARB message keeps its variants in its text",
        ),
        (
            put(when),
            "`bye` cannot be written: an ARB message keeps its variants in its text",
        ),
        (
            put(entry("@hello", "x", None)),
            "`@hello` cannot be written: a name that starts with `@` is not a message",
        ),
        (
            Change::Remove {
                locale: "de".parse().expect("it is a tag"),
                key: Key::new("bye"),
            },
            "`bye` cannot be written: it belongs in another file",
        ),
    ] {
        assert_eq!(refused(change), error);
    }
    let number = r#"{"a": "x", "@a": {"description": 3}}"#;
    assert_eq!(
        write(number, &[put(entry("a", "y", None))]),
        Ok(number.replace("\"x\"", "\"y\""))
    );
    let odd = r#"{"a": {}, "@b": 1}"#;
    assert_eq!(
        write(odd, &[put(entry("a", "x", None))])
            .expect_err("it is refused")
            .to_string(),
        "`a` cannot be written: something else has its name"
    );
    assert_eq!(
        write(odd, &[put(entry("b", "x", Some("d")))])
            .expect_err("it is refused")
            .to_string(),
        "`b` cannot be written: something else is where its description goes"
    );
}
