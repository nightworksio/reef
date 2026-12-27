//! What each message is given, and what cannot be named.

use std::collections::BTreeMap;

use lunarlight_codegen::Language;
use reef_config::{Framework, TypedPhp, TypedTs};
use reef_model::{Catalog, Entry, FormatId, Key, Message, Syntax, Variant, When};
use reef_typed::{Kind, Messages, Naming, Typed, Unreadable, php, rust, sources, typescript};

use crate::{config, messages};

/// The arguments of `key` among `messages`.
fn arguments(messages: &Messages, key: &str) -> Option<Vec<(String, Kind)>> {
    let typed = messages
        .list
        .iter()
        .find(|typed| typed.key.as_str() == key)
        .unwrap_or_else(|| panic!("{key} is there"));
    typed
        .arguments
        .as_ref()
        .map(|arguments| arguments.clone().into_iter().collect())
}

fn named(list: &[(&str, Kind)]) -> Vec<(String, Kind)> {
    list.iter()
        .map(|(name, kind)| ((*name).to_owned(), *kind))
        .collect()
}

#[test]
fn each_placeholder_is_an_argument_of_what_it_converts_its_value_as() {
    let all = messages(&config().typed.rust.formats);
    for (key, expected) in [
        (
            "app.greeting",
            Some(named(&[("0", Kind::Any), ("name", Kind::Any)])),
        ),
        // A count chooses vue-i18n's form, and i18next's.
        ("cart.items", Some(named(&[("count", Kind::Number)]))),
        ("common:item", Some(named(&[("count", Kind::Number)]))),
        ("common:place", Some(named(&[("count", Kind::Number)]))),
        // A nesting is no argument.
        ("common:welcome", Some(named(&[("name", Kind::Any)]))),
        ("link", Some(named(&[]))),
        (
            "common:price",
            Some(named(&[("amount", Kind::Number), ("day", Kind::Date)])),
        ),
        ("files", Some(named(&[("count", Kind::Number)]))),
        (
            "when",
            Some(named(&[("at", Kind::Date), ("who", Kind::Any)])),
        ),
        (
            "kind",
            Some(named(&[("gender", Kind::Text), ("said", Kind::Number)])),
        ),
        // Written as it is and as a number is a number; as a date and as a
        // number is either.
        ("odd", Some(named(&[("x", Kind::Number), ("y", Kind::Any)]))),
        ("auth.apples", Some(named(&[("count", Kind::Number)]))),
        ("tax::page.title", Some(named(&[("name", Kind::Any)]))),
        (
            "score",
            Some(named(&[
                ("1", Kind::Number),
                ("2", Kind::Text),
                ("3", Kind::Date),
            ])),
        ),
        (
            "songs",
            Some(named(&[("1", Kind::Number), ("count", Kind::Number)])),
        ),
        // gettext's messages are any program's, which says how it writes
        // its placeholders.
        ("Hello %s", None),
        ("common:broken", None),
        ("bad", None),
    ] {
        assert_eq!(arguments(&all, key), expected, "{key}");
    }
    let unread: Vec<&str> = all.unread.iter().map(Key::as_str).collect();
    assert_eq!(unread, ["bad", "common:broken"]);
}

#[test]
fn a_key_in_two_catalogs_is_the_first_ones() {
    let catalog = |text: &str| Catalog {
        path: "a.json".to_owned(),
        locale: "en".parse().unwrap(),
        namespace: None,
        entries: vec![Entry {
            key: Key::new("a"),
            message: Message::new(Syntax::Plain, text),
            description: None,
            state: None,
            references: vec![],
        }],
    };
    let (first, second) = (catalog("{one}"), catalog("{two}"));
    let all = Messages::of([(FormatId::VueI18n, &first), (FormatId::VueI18n, &second)]);
    assert_eq!(all.list.len(), 1);
    assert_eq!(arguments(&all, "a"), Some(named(&[("one", Kind::Any)])));
}

#[test]
fn a_message_in_message_format_2_is_read_as_one_and_a_context_counts_nothing() {
    let mut message = Message::new(Syntax::Mf2, "{$name} has {$count :number} files");
    message.variants[0].when = vec![When::Is {
        what: "context".to_owned(),
        value: "male".to_owned(),
    }];
    message.variants.push(Variant {
        when: vec![When::Is {
            what: "context".to_owned(),
            value: "female".to_owned(),
        }],
        text: "{$name} has files".to_owned(),
    });
    let catalog = Catalog {
        path: "a.json".to_owned(),
        locale: "en".parse().unwrap(),
        namespace: None,
        entries: vec![Entry {
            key: Key::new("a"),
            message,
            description: None,
            state: None,
            references: vec![],
        }],
    };
    let all = Messages::of([(FormatId::IcuJson, &catalog)]);
    assert!(!all.list[0].counted);
    assert_eq!(
        arguments(&all, "a"),
        Some(named(&[("count", Kind::Number), ("name", Kind::Any)]))
    );
}

#[test]
fn kinds_say_the_most_both_agree_on() {
    assert_eq!(Kind::Any.and(Kind::Number), Kind::Number);
    assert_eq!(Kind::Text.and(Kind::Any), Kind::Text);
    assert_eq!(Kind::Text.and(Kind::Text), Kind::Text);
    assert_eq!(Kind::Text.and(Kind::Date), Kind::Any);
}

/// Messages with `keys`, each with the arguments named.
fn keyed(keys: &[(&str, &[&str])]) -> Messages {
    Messages {
        list: keys
            .iter()
            .map(|(key, arguments)| Typed {
                key: Key::new(*key),
                format: FormatId::I18next,
                syntax: Syntax::Plain,
                variants: vec![],
                arguments: Some(
                    arguments
                        .iter()
                        .map(|name| ((*name).to_owned(), Kind::Text))
                        .collect::<BTreeMap<_, _>>(),
                ),
                counted: false,
            })
            .collect(),
        unread: vec![],
    }
}

#[test]
fn keys_that_give_one_name_or_none_are_each_named() {
    let settings = config().typed.php;
    let wrong = php(
        &keyed(&[("a.b", &[]), ("a_b", &[]), ("日本", &[])]),
        &settings,
    )
    .unwrap_err();
    assert_eq!(
        wrong,
        [
            Naming::Nameless {
                language: Language::Php,
                what: "the key `日本`".to_owned(),
            },
            Naming::Same {
                language: Language::Php,
                name: "A_B".to_owned(),
                what: vec!["the key `a.b`".to_owned(), "the key `a_b`".to_owned()],
            },
        ]
    );
    assert_eq!(
        wrong.iter().map(ToString::to_string).collect::<Vec<_>>(),
        [
            "the key `日本` gives no name in PHP",
            "the key `a.b` and the key `a_b` are each `A_B` in PHP",
        ]
    );
    let wrong = rust(&keyed(&[("a", &["user-name", "user_name"]), ("b", &["!"])])).unwrap_err();
    assert_eq!(
        wrong.iter().map(ToString::to_string).collect::<Vec<_>>(),
        [
            "the argument `user-name` of `a` and the argument `user_name` of `a` are each \
             `user_name` in Rust",
            "the argument `!` of `b` gives no name in Rust",
        ]
    );
}

#[test]
fn a_class_php_keeps_for_itself_is_refused() {
    let settings = TypedPhp {
        class: "App\\List".to_owned(),
        ..config().typed.php
    };
    let wrong = php(&keyed(&[]), &settings).unwrap_err();
    assert_eq!(wrong[0].to_string(), "`List` is a word PHP keeps");
    // A class in no namespace is written in none.
    let settings = TypedPhp {
        class: "Keys".to_owned(),
        ..config().typed.php
    };
    let written = php(&keyed(&[]), &settings).unwrap();
    assert!(!written.class.contains("namespace"), "{}", written.class);
    assert!(!written.stub.contains("trans_choice"), "{}", written.stub);
    assert!(written.stub.contains("@param \\Keys::*|null $key"));
}

#[test]
fn a_catalog_that_does_not_read_is_named() {
    let project = config().project;
    let files = ["lang/en.json".to_owned(), "lang/en/auth.php".to_owned()];
    let missing = |_: &str| Err("it is gone".to_owned());
    let found = sources(&project, &[FormatId::LaravelJson], &files, &missing).unwrap_err();
    assert_eq!(
        found,
        Unreadable {
            path: "lang/en.json".to_owned(),
            why: "it is gone".to_owned(),
        }
    );
    assert_eq!(found.to_string(), "lang/en.json: it is gone");
    let broken = |_: &str| Ok("{".to_owned());
    let found = sources(&project, &[FormatId::LaravelJson], &files, &broken).unwrap_err();
    assert!(found.why.starts_with("line 1: "), "{found}");
}

/// The catalog of one plain message `a`, which says `text`.
fn saying(text: &str) -> Catalog {
    Catalog {
        path: "a.json".to_owned(),
        locale: "en".parse().unwrap(),
        namespace: None,
        entries: vec![Entry {
            key: Key::new("a"),
            message: Message::new(Syntax::Plain, text),
            description: None,
            state: None,
            references: vec![],
        }],
    }
}

#[test]
fn a_format_of_the_project_s_own_says_nothing_of_its_value() {
    // One that ends as a number's conversion does, and one as short as one.
    let catalog = saying("{{a, padded}} {{b, hex}} {{c, ld}} {{d, uppercase}}");
    let all = Messages::of([(FormatId::I18next, &catalog)]);
    let expected = named(&[
        ("a", Kind::Any),
        ("b", Kind::Any),
        ("c", Kind::Number),
        ("d", Kind::Any),
    ]);
    assert_eq!(arguments(&all, "a"), Some(expected));
}

#[test]
fn one_library_is_set_apart_as_two_are_and_a_message_of_no_text_is_an_empty_one() {
    for (framework, module) in [
        (Framework::VueI18n, "vue-i18n"),
        (Framework::I18next, "i18next"),
    ] {
        let settings = TypedTs {
            frameworks: vec![framework],
            ..config().typed.ts
        };
        let written = typescript(&keyed(&[("empty", &[])]), &settings);
        let imported = format!("import \"{module}\";\n\n/**");
        assert!(written.contains(&imported), "{written}");
        if framework == Framework::I18next {
            assert!(written.contains("\"empty\": \"\";"), "{written}");
        }
    }
}

#[test]
fn a_translation_is_read_only_where_it_holds_the_source_s_text_too() {
    let text = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\
                [[catalog]]\nformat = \"xliff\"\npath = \"x/{locale}.xlf\"\n\
                [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n";
    let project = reef_config::read("reef.toml", text).unwrap().project;
    let files = ["lang/en.json", "lang/nl.json", "x/nl.xlf"].map(str::to_owned);
    let read = |path: &str| match path {
        "lang/en.json" => Ok("{\"Save\": \"Save\"}".to_owned()),
        "x/nl.xlf" => Ok("<?xml version=\"1.0\"?>\n\
             <xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\
             <file source-language=\"en\" target-language=\"nl\" datatype=\"plaintext\" \
             original=\"a\"><body><trans-unit id=\"hello\"><source>Hello</source>\
             <target>Hallo</target></trans-unit></body></file></xliff>\n"
            .to_owned()),
        other => Err(format!("{other} is read")),
    };
    let formats = [FormatId::Xliff, FormatId::LaravelJson];
    let found = sources(&project, &formats, &files, &read).unwrap();
    let keys: Vec<(FormatId, &str)> = found
        .iter()
        .flat_map(|(format, catalog)| {
            catalog
                .entries
                .iter()
                .map(|one| (*format, one.key.as_str()))
        })
        .collect();
    let expected = [(FormatId::LaravelJson, "Save"), (FormatId::Xliff, "hello")];
    assert_eq!(keys, expected);
}
