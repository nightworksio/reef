use reef_formats::{Change, Error, File, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, Syntax, Variant,
};

use crate::golden;

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::IcuJson,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Icu,
        namespace: None,
        front_matter: vec![],
        states: None,
    }
}

fn dutch() -> Locale {
    "nl".parse().expect("it is a tag")
}

/// What `then` answers for the Dutch file at `path`, which holds `text`.
fn file<T>(path: &str, text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: dutch(),
        locales: vec![],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog(&path.replace("nl", "{locale}"));
    let places = places(&project, &files, &[path.to_owned()]);
    then(&File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn write(path: &str, text: &str, changes: &[Change]) -> Result<String, Error> {
    let format = reef_formats::format(FormatId::IcuJson).expect("it is a format");
    file(path, text, |file| format.write(file, changes))
}

fn put(key: &str, text: &str) -> Change {
    Change::Put {
        locale: dutch(),
        entry: entry(key, text),
    }
}

fn remove(key: &str) -> Change {
    Change::Remove {
        locale: dutch(),
        key: Key::new(key),
    }
}

fn entry(key: &str, text: &str) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message::new(Syntax::Icu, text),
        description: None,
        state: None,
        references: Vec::new(),
    }
}

#[test]
fn real_files_are_kept() {
    golden::check(&catalog("**/locales/{locale}.json"));
}

#[test]
fn a_key_is_the_names_that_lead_to_it() {
    let format = reef_formats::format(FormatId::IcuJson).expect("it is a format");
    let text = r#"{"a": {"b": "c"}, "a.b": "d", "e": 1}"#;
    let expected = |path: &str, namespace: Option<&str>, key: &str| Catalog {
        path: path.to_owned(),
        locale: dutch(),
        namespace: namespace.map(str::to_owned),
        entries: vec![entry(key, "c")],
    };
    for (path, namespace, key) in [
        ("nl.json", None, "a.b"),
        ("messages/nl/shop.json", Some("shop"), "shop.a.b"),
    ] {
        let read = file(path, text, |file| format.read(file));
        assert_eq!(read, Ok(vec![expected(path, namespace, key)]));
    }
    assert!(file("nl.json", "", |file| format.read(file)).is_err());
}

#[test]
fn a_new_file_takes_messages() {
    let format = reef_formats::format(FormatId::IcuJson).expect("it is a format");
    let empty = format.empty(&dutch(), &dutch());
    assert_eq!(
        write("m/nl/shop.json", &empty, &[put("shop.a.b", "c")]),
        Ok("{\n  \"a\": {\n    \"b\": \"c\"\n  }\n}\n".to_owned())
    );
}

#[test]
fn a_new_key_is_flat_where_the_others_are() {
    let write = |text: &str, change| write("nl.json", text, &[change]).expect("it is written");
    assert_eq!(
        write(r#"{"b.c":"d"}"#, put("a.b", "x")),
        r#"{"b.c":"d","a.b":"x"}"#
    );
    assert_eq!(write(r#"{"b.c":"d"}"#, put("b.c", "x")), r#"{"b.c":"x"}"#);
    assert_eq!(
        write(r#"{"b":{"c":"d"}}"#, put("b.d", "x")),
        r#"{"b":{"c":"d","d":"x"}}"#
    );
}

#[test]
fn only_messages_are_taken_out() {
    let text = r#"{"a":{"b":"c"},"d":"e"}"#;
    let write = |changes: &[Change]| write("nl.json", text, changes).expect("it is written");
    assert_eq!(write(&[remove("a"), remove("x")]), text);
    assert_eq!(write(&[remove("a.b")]), r#"{"d":"e"}"#);
    assert_eq!(write(&[put("x.y", "z"), remove("x.y")]), text);
}

#[test]
fn what_the_file_cannot_hold_is_refused() {
    let refused = |change: Change| {
        write("m/nl/a.json", r#"{"b":"c"}"#, &[put("a.b", "x"), change])
            .expect_err("it is refused")
            .to_string()
    };
    assert_eq!(
        refused(put("b", "x")),
        "`b` cannot be written: it belongs in another file"
    );
    assert_eq!(
        refused(Change::Remove {
            locale: "de".parse().expect("it is a tag"),
            key: Key::new("a.b"),
        }),
        "`a.b` cannot be written: it belongs in another file"
    );
    assert_eq!(
        refused(put("a.b.c", "x")),
        "`a.b.c` cannot be written: another message is where its name leads"
    );
    let mut entry = entry("a.b", "x");
    entry.message.variants.push(Variant {
        when: vec![],
        text: "y".to_owned(),
    });
    assert_eq!(
        refused(Change::Put {
            locale: dutch(),
            entry,
        }),
        "`a.b` cannot be written: an ICU message keeps its variants in its text"
    );
}

#[test]
fn an_item_of_an_array_is_a_message() {
    let format = reef_formats::format(FormatId::IcuJson).expect("it is a format");
    let text = r#"{"steps": ["a", 1, {"b": "c"}]}"#;
    let read = file("nl.json", text, |file| format.read(file));
    let entries = read.map(|mut catalogs| catalogs.remove(0).entries);
    assert_eq!(
        entries,
        Ok(vec![entry("steps.0", "a"), entry("steps.2.b", "c")])
    );
    let write = |changes: &[Change]| write("nl.json", text, changes).expect("it is written");
    assert_eq!(
        write(&[put("steps.0", "x")]),
        r#"{"steps": ["x", 1, {"b": "c"}]}"#
    );
    assert_eq!(
        write(&[remove("steps.0")]),
        r#"{"steps": [null, 1, {"b": "c"}]}"#
    );
    assert_eq!(write(&[remove("steps.2.b")]), r#"{"steps": ["a", 1]}"#);
    assert_eq!(
        write(&[put("steps.3", "d")]),
        r#"{"steps": ["a", 1, {"b": "c"}, "d"]}"#
    );
    let gap = write_err(text, put("steps.5", "d"));
    assert_eq!(
        gap,
        "`steps.5` cannot be written: another message is where its name leads"
    );
}

fn write_err(text: &str, change: Change) -> String {
    write("nl.json", text, &[change])
        .expect_err("it is refused")
        .to_string()
}
