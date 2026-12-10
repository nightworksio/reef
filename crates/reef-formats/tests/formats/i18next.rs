use reef_formats::{Change, Error, File, places};
use reef_model::{
    Catalog, CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, Syntax, Variant, When,
};

use crate::golden;

fn catalog(path: &str) -> CatalogFiles {
    CatalogFiles {
        format: FormatId::I18next,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        states: None,
        front_matter: vec![],
        namespace: None,
    }
}

fn polish() -> Locale {
    "pl".parse().expect("it is a tag")
}

/// What `then` answers for the Polish file at `path`, which holds `text`.
fn file<T>(path: &str, text: &str, then: impl FnOnce(&File<'_>) -> T) -> T {
    let project = Project {
        source: polish(),
        locales: vec![],
        catalogs: vec![],
        roots: vec![],
    };
    let files = catalog(&path.replace("pl", "{locale}"));
    let places = places(&project, &files, &[path.to_owned()]);
    then(&File {
        files: &files,
        place: &places[0],
        source: &project.source,
        text,
    })
}

fn read(path: &str, text: &str) -> Vec<Entry> {
    let format = reef_formats::format(FormatId::I18next).expect("it is a format");
    let mut catalogs = file(path, text, |file| format.read(file)).expect("it is read");
    assert_eq!(catalogs.len(), 1);
    catalogs.remove(0).entries
}

fn write(text: &str, changes: &[Change]) -> Result<String, Error> {
    let format = reef_formats::format(FormatId::I18next).expect("it is a format");
    file("pl.json", text, |file| format.write(file, changes))
}

fn written(text: &str, changes: &[Change]) -> String {
    write(text, changes).expect("it is written")
}

fn plural(category: &str) -> When {
    When::Plural(category.to_owned())
}

fn context(value: &str) -> When {
    When::Is {
        what: "context".to_owned(),
        value: value.to_owned(),
    }
}

fn entry(key: &str, variants: &[(&[When], &str)]) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message {
            syntax: Syntax::Plain,
            variants: variants
                .iter()
                .map(|(when, text)| Variant {
                    when: when.to_vec(),
                    text: (*text).to_owned(),
                })
                .collect(),
        },
        description: None,
        state: None,
        references: Vec::new(),
    }
}

fn put(entry: Entry) -> Change {
    Change::Put {
        locale: polish(),
        entry,
    }
}

fn remove(key: &str) -> Change {
    Change::Remove {
        locale: polish(),
        key: Key::new(key),
    }
}

#[test]
fn real_files_are_kept() {
    golden::check(&catalog("**/locales/{locale}/*.json"));
}

#[test]
fn plural_forms_are_one_message_and_a_context_is_a_key() {
    let text = r#"{
  "item_one": "{{count}} rzecz",
  "item_few": "{{count}} rzeczy",
  "item_other": "{{count}} rzeczy",
  "friend": "Przyjaciel",
  "friend_male": "Kolega",
  "friend_male_one": "Jeden kolega",
  "friend_male_other": "{{count}} kolegów",
  "place_ordinal_one": "{{count}}.",
  "place_ordinal_other": "{{count}}.",
  "save_changes": "Zapisz",
  "step_one": "Krok 1",
  "step_two": "Krok 2",
  "menu": {"open": "Otwórz", "open_now": "Teraz", "list": ["a", "b"], "n": 1}
}"#;
    let ordinal = |category: &str| When::Ordinal(category.to_owned());
    assert_eq!(
        read("locales/pl/common.json", text),
        [
            entry(
                "common:item",
                &[
                    (&[plural("one")], "{{count}} rzecz"),
                    (&[plural("few")], "{{count}} rzeczy"),
                    (&[plural("other")], "{{count}} rzeczy"),
                ]
            ),
            entry("common:friend", &[(&[], "Przyjaciel")]),
            entry(
                "common:friend_male",
                &[
                    (&[], "Kolega"),
                    (&[plural("one")], "Jeden kolega"),
                    (&[plural("other")], "{{count}} kolegów"),
                ]
            ),
            entry(
                "common:place",
                &[
                    (&[ordinal("one")], "{{count}}."),
                    (&[ordinal("other")], "{{count}}."),
                ]
            ),
            entry("common:save_changes", &[(&[], "Zapisz")]),
            entry("common:step_one", &[(&[], "Krok 1")]),
            entry("common:step_two", &[(&[], "Krok 2")]),
            entry("common:menu.open", &[(&[], "Otwórz")]),
            entry("common:menu.open_now", &[(&[], "Teraz")]),
            entry("common:menu.list.0", &[(&[], "a")]),
            entry("common:menu.list.1", &[(&[], "b")]),
        ]
    );
}

#[test]
fn a_file_without_a_namespace_has_keys_without_one() {
    let text = r#"{"a.b_one": "x", "a.b_other": "y", "a": {"b": "z"}}"#;
    assert_eq!(
        read("pl.json", text),
        [entry(
            "a.b",
            &[(&[plural("one")], "x"), (&[plural("other")], "y")]
        )]
    );
}

#[test]
fn a_new_message_has_its_forms_together() {
    let text = "{\n  \"b\": \"c\"\n}\n";
    let item = entry(
        "a.item",
        &[(&[plural("one")], "x"), (&[plural("other")], "y")],
    );
    assert_eq!(
        written(text, &[put(item)]),
        "{\n  \"b\": \"c\",\n  \"a\": {\n    \"item_one\": \"x\",\n    \"item_other\": \"y\"\n  }\n}\n"
    );
    // A flat file stays flat.
    let flat = r#"{"e.f": "g", "b.c": "d"}"#;
    let friend = entry("a.friend", &[(&[], "x"), (&[plural("other")], "y")]);
    assert_eq!(
        written(flat, &[put(friend)]),
        r#"{"e.f": "g", "b.c": "d", "a.friend": "x", "a.friend_other": "y"}"#
    );
}

#[test]
fn a_new_form_comes_after_the_one_before_it() {
    let text = r#"{"item_one": "x", "item_other": "z", "b": "c"}"#;
    let item = entry(
        "item",
        &[
            (&[plural("one")], "x"),
            (&[plural("few")], "y"),
            (&[plural("other")], "z"),
        ],
    );
    assert_eq!(
        written(text, &[put(item)]),
        r#"{"item_one": "x", "item_few": "y", "item_other": "z", "b": "c"}"#
    );
    let fewer = entry("item", &[(&[], "w")]);
    assert_eq!(written(text, &[put(fewer)]), r#"{"b": "c", "item": "w"}"#);
    assert_eq!(
        written(text, &[remove("item"), remove("x")]),
        r#"{"b": "c"}"#
    );
    assert_eq!(written(text, &[remove("item_one")]), text);
}

#[test]
fn what_the_file_cannot_hold_is_refused() {
    let text = r#"{"box_one": "x", "menu": {"a": "b"}, "item_one": "c", "item_other": "d"}"#;
    let refused = |change: Change| {
        write(text, &[change])
            .expect_err("it is refused")
            .to_string()
    };
    let other = "i18next keeps only plural forms apart; a context is a key of its own";
    let counted = When::Count {
        from: Some(0),
        to: Some(0),
    };
    let device = When::Is {
        what: "device".to_owned(),
        value: "phone".to_owned(),
    };
    for when in [
        vec![counted],
        vec![device],
        vec![context("male")],
        vec![plural("one"), context("male")],
        vec![plural("lots")],
        vec![When::Ordinal("lots".to_owned())],
        vec![context("")],
        vec![plural("one"), plural("other")],
    ] {
        let found = refused(put(entry("a", &[(&when, "x")])));
        assert_eq!(found, format!("`a` cannot be written: {other}"), "{when:?}");
    }
    assert_eq!(
        refused(put(entry("a", &[]))),
        "`a` cannot be written: it has no text"
    );
    let otherwise = "it would be read otherwise, or change how a message beside it is read";
    for entry in [
        // `box_one` would be its form.
        entry("box", &[(&[plural("other")], "x")]),
        // Without `other`, `one` is no plural form.
        entry("pot", &[(&[plural("one")], "x")]),
        // The two texts would have one name.
        entry("box", &[(&[], "x"), (&[], "y")]),
        // `item_one` is a form of `item` already.
        entry("item_one", &[(&[], "x")]),
    ] {
        let key = entry.key.clone();
        assert_eq!(
            refused(put(entry)),
            format!("`{key}` cannot be written: {otherwise}")
        );
    }
    assert_eq!(
        refused(put(entry("menu", &[(&[], "x")]))),
        "`menu` cannot be written: another message is where its name leads"
    );
    assert_eq!(
        refused(Change::Remove {
            locale: "de".parse().expect("it is a tag"),
            key: Key::new("menu.a"),
        }),
        "`menu.a` cannot be written: it belongs in another file"
    );
}

#[test]
fn a_namespace_is_a_file() {
    let format = reef_formats::format(FormatId::I18next).expect("it is a format");
    let empty = format.empty(&polish(), &polish());
    let change = put(entry("shop:a.b", &[(&[], "c")]));
    let written = file("locales/pl/shop.json", &empty, |file| {
        format.write(file, std::slice::from_ref(&change))
    });
    assert_eq!(
        written,
        Ok("{\n  \"a\": {\n    \"b\": \"c\"\n  }\n}\n".to_owned())
    );
    let elsewhere = put(entry("common:a", &[(&[], "c")]));
    let refused = file("locales/pl/shop.json", &empty, |file| {
        format.write(file, &[elsewhere])
    });
    assert!(matches!(refused, Err(Error::Refused { .. })));
    assert!(file("pl.json", "[", |file| format.read(file)).is_err());
    assert!(file("pl.json", "[", |file| format.write(file, &[])).is_err());
}

#[test]
fn a_catalog_is_its_file() {
    let format = reef_formats::format(FormatId::I18next).expect("it is a format");
    let read = file("locales/pl/shop.json", "{}", |file| format.read(file));
    assert_eq!(
        read,
        Ok(vec![Catalog {
            path: "locales/pl/shop.json".to_owned(),
            locale: polish(),
            namespace: Some("shop".to_owned()),
            entries: vec![],
        }])
    );
}

#[test]
fn an_ordinal_is_written_beside_its_kin_in_its_object() {
    let ordinal = |category: &str| When::Ordinal(category.to_owned());
    let place = entry(
        "menu.place",
        &[(&[ordinal("one")], "x"), (&[ordinal("other")], "y")],
    );
    assert_eq!(
        written(r#"{"menu": {"a": "b"}}"#, &[put(place)]),
        r#"{"menu": {"a": "b","place_ordinal_one": "x","place_ordinal_other": "y"}}"#
    );
    // `box_one` beside it would be its form.
    let refused = write(
        r#"{"menu": {"box_one": "x"}}"#,
        &[put(entry("menu.box", &[(&[plural("other")], "y")]))],
    );
    assert!(matches!(refused, Err(Error::Refused { .. })));
}
