use reef_model::Variant;

use super::*;
use crate::text::tests::{locale, plurals};

#[test]
fn a_message_is_held_with_what_its_format_writes_and_its_language_needs() {
    let message = plurals(
        "You have :count invoice",
        "Pay <b>:count</b> {{ name }} now",
    );
    let original = Original::of(
        &message,
        FormatId::LaravelPhp,
        &locale("pl"),
        Some(Limit::characters(9)),
    );
    assert_eq!(
        original,
        Original {
            into: locale("pl"),
            syntax: Syntax::Plain,
            writes: Some(Style::Laravel),
            texts: vec![
                Said::new("one", "You have :count invoice"),
                Said::new("other", "Pay <b>:count</b> {{ name }} now"),
            ],
            values: vec![":count".to_owned(), "{{ name }}".to_owned()],
            passed: Vec::new(),
            handed: false,
            // As Laravel counts them, and not as CLDR does.
            plurals: vec!["one", "few", "many"],
            ordinals: Vec::new(),
            one_for_all: false,
            limit: Some(Limit::characters(9)),
            library: None,
        }
    );
}

#[test]
fn only_a_message_with_a_form_has_its_categories() {
    let plain = Original::of(
        &Message::new(Syntax::Icu, "{n, plural, one {#} other {#}}"),
        FormatId::Po,
        &locale("en"),
        None,
    );
    assert_eq!(
        (
            plain.writes,
            plain.plurals.len(),
            plain.ordinals.len(),
            plain.values.clone()
        ),
        (None, 0, 0, vec!["n".to_owned()])
    );
    assert_eq!(plain.expected(), [""]);
    let ordinal = Message {
        syntax: Syntax::Plain,
        variants: vec![Variant {
            when: vec![When::Ordinal("one".to_owned())],
            text: "1st".to_owned(),
        }],
    };
    let ordinal = Original::of(&ordinal, FormatId::Po, &locale("en"), None);
    assert_eq!(
        (ordinal.plurals.len(), ordinal.ordinals),
        (0, vec!["one", "two", "few", "other"])
    );
}

#[test]
fn a_text_is_held_to_its_own_condition_or_else_other_or_else_the_first() {
    let message = Message {
        syntax: Syntax::Plain,
        variants: vec![
            Variant {
                when: vec![When::Count {
                    from: Some(0),
                    to: Some(0),
                }],
                text: "none".to_owned(),
            },
            Variant {
                when: vec![When::Ordinal("other".to_owned())],
                text: "nth".to_owned(),
            },
            Variant {
                when: vec![When::Plural("other".to_owned())],
                text: "many".to_owned(),
            },
        ],
    };
    let original = Original::of(&message, FormatId::Po, &locale("en"), None);
    assert_eq!(original.source_of("=0"), "none");
    assert_eq!(original.source_of("few"), "many");
    assert_eq!(original.source_of("ordinal:few"), "nth");
    assert_eq!(original.source_of("device=mac"), "none");
    let empty = Message {
        syntax: Syntax::Plain,
        variants: Vec::new(),
    };
    let empty = Original::of(&empty, FormatId::Po, &locale("en"), None);
    assert_eq!((empty.source_of(""), empty.expected().len()), ("", 0));
}

#[test]
fn ordinals_and_selects_are_asked_for_by_the_language() {
    let variant = |when: Vec<When>, text: &str| Variant {
        when,
        text: text.to_owned(),
    };
    let is_mac = When::Is {
        what: "device".to_owned(),
        value: "mac".to_owned(),
    };
    let message = Message {
        syntax: Syntax::Plain,
        variants: vec![
            variant(vec![When::Ordinal("one".to_owned())], "1st place"),
            variant(vec![When::Ordinal("other".to_owned())], "nth place"),
            variant(vec![When::Plural("one".to_owned()), is_mac], "One on a Mac"),
        ],
    };
    let of = |into: &str| Original::of(&message, FormatId::Po, &locale(into), None).expected();
    assert_eq!(
        of("en"),
        [
            "ordinal:one",
            "ordinal:two",
            "ordinal:few",
            "ordinal:other",
            "one&device=mac",
            "other&device=mac"
        ]
    );
    assert_eq!(
        of("nl"),
        ["ordinal:other", "one&device=mac", "other&device=mac"]
    );
}
