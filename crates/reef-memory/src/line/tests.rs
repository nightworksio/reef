use reef_model::When;

use super::*;
use crate::testing::{instant, plain, plurals};

fn welcome() -> Unit {
    Unit {
        source: plain("Hello :name"),
        target: plain("Hallo :name"),
        key: Some(Key::new("welcome")),
        note: Some("On the \"home\" page\n\tfirst".to_owned()),
        origin: Origin::Engine("deepl".to_owned()),
        state: Some(State::new("machine")),
        at: instant("2026-12-05T10:00:00Z"),
    }
}

#[test]
fn a_unit_is_one_line_with_its_fields_in_one_order() {
    let line = write(&welcome());
    assert_eq!(
        line,
        r#"{"source":"Hello :name","target":"Hallo :name","key":"welcome","note":"On the \"home\" page\n\tfirst","origin":"engine:deepl","state":"machine","at":"2026-12-05T10:00:00Z"}"#
    );
    assert_eq!(read(&line, 1), Ok(welcome()));
}

#[test]
fn what_is_not_known_is_left_out() {
    let unit = Unit {
        key: None,
        note: None,
        state: None,
        origin: Origin::Human(None),
        ..welcome()
    };
    let line = write(&unit);
    assert_eq!(
        line,
        r#"{"source":"Hello :name","target":"Hallo :name","origin":"human","at":"2026-12-05T10:00:00Z"}"#
    );
    assert_eq!(read(&line, 1), Ok(unit));
}

#[test]
fn a_message_with_variants_is_an_object_in_the_catalog_order() {
    let unit = Unit {
        source: plurals(Syntax::Icu, &[("one", "1 file"), ("other", "{n} files\\")]),
        target: plurals(
            Syntax::Icu,
            &[
                ("other", "{n} pliku"),
                ("one", "1 plik"),
                ("few", "{n} pliki"),
                ("many", "{n} plików"),
            ],
        ),
        ..welcome()
    };
    let line = write(&unit);
    assert!(line.starts_with(
        r#"{"source":{"one":"1 file","other":"{n} files\\"},"target":{"other":"{n} pliku","one":"1 plik","few":"{n} pliki","many":"{n} plików"},"syntax":"icu","#
    ));
    assert_eq!(read(&line, 1), Ok(unit));
    let mf2 = Unit {
        source: Message::new(Syntax::Mf2, "Hi {$name}\r\u{1}"),
        target: Message::new(Syntax::Mf2, "Hoi {$name}"),
        ..welcome()
    };
    let line = write(&mf2);
    assert!(
        line.contains(r#""source":"Hi {$name}\r\u0001","target":"Hoi {$name}","syntax":"mf2""#)
    );
    assert_eq!(read(&line, 1), Ok(mf2));
}

#[test]
fn a_text_alone_in_a_message_with_conditions_is_still_an_object() {
    let source = Message {
        syntax: Syntax::Plain,
        variants: vec![Variant {
            when: vec![When::Plural("other".to_owned())],
            text: "files".to_owned(),
        }],
    };
    assert_eq!(texts(&source), r#"{"other":"files"}"#);
}

#[test]
fn a_line_that_is_no_unit_says_what_is_wrong_and_where() {
    let wrong = |line: &str| {
        let mistake = read(line, 7).unwrap_err();
        assert_eq!(mistake.line, 7);
        (mistake.column, mistake.what, mistake.fix)
    };
    let (column, what, fix) = wrong(
        r#"{"source":"a","target":"b","origin":"human","at":"2026-12-05T10:00:00Z","by":"x"}"#,
    );
    assert_eq!(column, 76);
    assert!(what.starts_with("unknown field `by`"), "{what}");
    assert_eq!(
        fix,
        "remove it, or read the file with the Reef that wrote it"
    );
    let (_, what, fix) = wrong(r#"{"source":"a","target":"b","origin":"human"}"#);
    assert_eq!(
        (what.as_str(), fix.as_str()),
        ("missing field `at`", "add it")
    );
    let (_, what, fix) = wrong("{not json");
    assert!(what.starts_with("key must be a string"), "{what}");
    assert_eq!(
        fix,
        "write one unit as one JSON object on one line, as Reef does"
    );
    let (column, what, fix) =
        wrong(r#"{"source":"a","target":"b","origin":"human","at":"yesterday"}"#);
    assert_eq!(column, 1);
    assert!(what.starts_with("`yesterday` is no time: "), "{what}");
    assert_eq!(fix, "write it as RFC 3339 in UTC, as 2026-12-05T10:00:00Z");
    let (_, what, fix) =
        wrong(r#"{"source":"a","target":"b","origin":"robot","at":"2026-12-05T10:00:00Z"}"#);
    assert!(what.starts_with("`robot` is no origin"), "{what}");
    assert_eq!(fix, "write who translated it");
}

#[test]
fn the_texts_of_a_message_are_checked_as_they_are_read() {
    let wrong = |source: &str| {
        let line = format!(
            r#"{{"source":{source},"target":"b","origin":"human","at":"2026-12-05T10:00:00Z"}}"#
        );
        read(&line, 1).unwrap_err().what
    };
    assert_eq!(wrong("{}"), "a message has at least one text");
    assert_eq!(wrong(r#"{"one":"a","one":"b"}"#), "`one` is here twice");
    assert_eq!(
        wrong(r#"{"=x":"a"}"#),
        "`=x` is a count, and `x` is no whole number or `*`"
    );
    assert_eq!(
        wrong("3"),
        "invalid type: integer `3`, expected a text, or an object of texts by their conditions"
    );
}
