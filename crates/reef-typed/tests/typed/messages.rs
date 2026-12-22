//! What each message is given, and what cannot be named.

use std::collections::BTreeMap;

use lunarlight_codegen::Language;
use reef_config::TypedPhp;
use reef_model::{Catalog, Entry, FormatId, Key, Message, Syntax, Variant, When};
use reef_typed::{Kind, Messages, Naming, Typed, Unreadable, php, rust, sources};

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

fn named(list: &[(&str, Kind)]) -> Option<Vec<(String, Kind)>> {
    Some(
        list.iter()
            .map(|(name, kind)| ((*name).to_owned(), *kind))
            .collect(),
    )
}

#[test]
fn each_placeholder_is_an_argument_of_what_it_converts_its_value_as() {
    let all = messages(&config().typed.rust.formats);
    for (key, expected) in [
        (
            "app.greeting",
            named(&[("0", Kind::Any), ("name", Kind::Any)]),
        ),
        // A count chooses vue-i18n's form, and i18next's.
        ("cart.items", named(&[("count", Kind::Number)])),
        ("common:item", named(&[("count", Kind::Number)])),
        ("common:place", named(&[("count", Kind::Number)])),
        // A nesting is no argument.
        ("common:welcome", named(&[("name", Kind::Any)])),
        ("link", named(&[])),
        (
            "common:price",
            named(&[("amount", Kind::Number), ("day", Kind::Date)]),
        ),
        ("files", named(&[("count", Kind::Number)])),
        ("when", named(&[("at", Kind::Date), ("who", Kind::Any)])),
        (
            "kind",
            named(&[("gender", Kind::Text), ("said", Kind::Number)]),
        ),
        // Written as it is and as a number is a number; as a date and as a
        // number is either.
        ("odd", named(&[("x", Kind::Number), ("y", Kind::Any)])),
        ("auth.apples", named(&[("count", Kind::Number)])),
        ("tax::page.title", named(&[("name", Kind::Any)])),
        (
            "score",
            named(&[("1", Kind::Number), ("2", Kind::Text), ("3", Kind::Date)]),
        ),
        (
            "songs",
            named(&[("1", Kind::Number), ("count", Kind::Number)]),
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
fn a_message_says_its_texts_in_its_doc() {
    let all = messages(&config().typed.rust.formats);
    let doc = |key: &str| {
        let found = all.list.iter().find(|typed| typed.key.as_str() == key);
        found.map(Typed::doc).unwrap_or_default()
    };
    assert_eq!(doc("app.title"), "Reef");
    assert_eq!(
        doc("cart.items"),
        "{0}: no items\n{1}: one item\notherwise: {count} items\n"
    );
    assert_eq!(
        doc("common:place"),
        "ordinal one: {{count}}st\nordinal other: {{count}}th\n"
    );
    assert_eq!(doc("auth.apples"), "{0}: No apples\n[1,*]: :count apples\n");
    let typed = Typed {
        key: Key::new("a"),
        format: FormatId::Xcstrings,
        syntax: Syntax::Plain,
        variants: vec![
            Variant {
                when: vec![When::Is {
                    what: "device".to_owned(),
                    value: "iphone".to_owned(),
                }],
                text: "Tap".to_owned(),
            },
            Variant {
                when: vec![When::Count {
                    from: None,
                    to: Some(3),
                }],
                text: "Few".to_owned(),
            },
        ],
        arguments: None,
        counted: false,
    };
    assert_eq!(typed.doc(), "device iphone: Tap\n[*,3]: Few\n");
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
    assert_eq!(arguments(&all, "a"), named(&[("one", Kind::Any)]));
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
