//! Whatever the keys and texts of a catalog, what is written reads back.

use std::collections::BTreeMap;

use proptest::prelude::*;
use reef_config::Framework;
use reef_model::{FormatId, Key, Syntax, Variant, When};
use reef_typed::{Kind, Messages, Typed, php, rust, typescript};

use crate::config;
use crate::golden::{php_reads, rust_reads, typescript_reads};

/// Text from anywhere: quotes, `*/`, `?>`, `${`, controls and right-to-left
/// overrides among the rest.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            Just("*/".to_owned()),
            Just("?>".to_owned()),
            Just("${".to_owned()),
            Just("\"".to_owned()),
            Just("'".to_owned()),
            Just("\\".to_owned()),
            Just("\n".to_owned()),
            Just("\u{202e}".to_owned()),
            Just(".".to_owned()),
            Just(":".to_owned()),
            "[a-zA-Z0-9 _-]{1,4}",
            any::<char>().prop_map(String::from),
        ],
        0..8,
    )
    .prop_map(|parts| parts.concat())
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        Just(Kind::Text),
        Just(Kind::Number),
        Just(Kind::Date),
        Just(Kind::Any),
    ]
}

fn typed() -> impl Strategy<Value = Typed> {
    (
        text(),
        prop::collection::vec(("one|other|few", text()), 1..3),
        prop::option::of(prop::collection::btree_map(text(), kind(), 0..3)),
        prop_oneof![Just(FormatId::I18next), Just(FormatId::VueI18n)],
        prop_oneof![Just(Syntax::Plain), Just(Syntax::Icu)],
        any::<bool>(),
    )
        .prop_map(|(key, forms, arguments, format, syntax, counted)| Typed {
            key: Key::new(key),
            format,
            syntax,
            variants: forms
                .into_iter()
                .map(|(category, text)| Variant {
                    when: if counted {
                        vec![When::Plural(category)]
                    } else {
                        vec![]
                    },
                    text,
                })
                .collect(),
            arguments,
            counted,
        })
}

fn messages() -> impl Strategy<Value = Messages> {
    prop::collection::vec(typed(), 0..6).prop_map(|list| {
        let mut keyed = BTreeMap::new();
        for typed in list {
            keyed.entry(typed.key.clone()).or_insert(typed);
        }
        Messages {
            list: keyed.into_values().collect(),
            unread: vec![],
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn typescript_reads_back(messages in messages()) {
        let mut settings = config().typed.ts;
        settings.frameworks = vec![Framework::VueI18n, Framework::I18next];
        let written = typescript(&messages, &settings);
        prop_assert!(typescript_reads(&written), "{}", written);
    }

    #[test]
    fn php_reads_back_where_each_key_is_named(messages in messages()) {
        if let Ok(written) = php(&messages, &config().typed.php) {
            prop_assert!(php_reads(&written.class), "{}", written.class);
            prop_assert!(php_reads(&written.stub), "{}", written.stub);
        }
    }

    #[test]
    fn rust_reads_back_where_each_key_is_named(messages in messages()) {
        if let Ok(written) = rust(&messages) {
            prop_assert!(rust_reads(&written), "{}", written);
        }
    }
}
