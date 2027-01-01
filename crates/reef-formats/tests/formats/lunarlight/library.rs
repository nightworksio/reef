//! What the library that shows a crate's messages finds wrong with them.

use reef_formats::{Fault, FaultKind};

use super::*;

const ARGUED: &str = r#"[refused]
note = "What the lock says of a key."
message = "the lock refused: {$why}"
arguments.why = { kind = "text", shown = "public", holds = "words" }

[tried]
note = "How often a key was tried."
message = "{$key} was tried {$n} times"
arguments.key = { kind = "text", shown = "private", holds = "name" }
arguments.n = { kind = "whole", shown = "public" }
"#;

/// What is wrong with `text` as the translation of `key` into `tag`, each by
/// its kind.
fn faults(key: &str, tag: &str, text: &str) -> Vec<(FaultKind, String)> {
    let beside = [("catalog.toml", SETTINGS)];
    let libraries = with("en.toml", ARGUED, &beside, |format, file| {
        format.libraries(file).expect("it is read")
    });
    let keys: Vec<&str> = libraries.keys().map(Key::as_str).collect();
    assert_eq!(keys, ["door.refused", "door.tried"]);
    let found = libraries[&Key::new(key)].faults(&tag.parse().expect("it is a tag"), text);
    let found = found.into_iter();
    found.map(|Fault { kind, what }| (kind, what)).collect()
}

#[test]
fn a_translation_is_held_to_what_its_message_declares() {
    assert_eq!(faults("door.refused", "nl", "geweigerd: {$why}"), []);
    assert_eq!(
        faults("door.refused", "nl", "geweigerd om {$why}"),
        [(
            FaultKind::Argument,
            "$why is somebody else's words, and no colon or quote introduces them".to_owned()
        )]
    );
    // However its language is spelled, and as plainly or not as the English
    // writes it.
    assert_eq!(faults("door.tried", "iw", "{$key} {$n :integer}"), []);
    assert_eq!(
        faults("door.tried", "nl", "{$key} {$n :date}"),
        [(
            FaultKind::Argument,
            "$n is a whole, which :date does not write".to_owned()
        )]
    );
}

#[test]
fn what_the_checks_say_themselves_is_said_once() {
    // No message, an argument the English has not, and a category of another
    // language with markup that is not closed.
    assert_eq!(faults("door.tried", "nl", "{$"), []);
    assert_eq!(faults("door.tried", "nl", "{$other}"), []);
    let few = ".input {$n :integer}\n.match $n\nfew {{{#b}{$key}}}\n* {{{$key}}}";
    assert_eq!(faults("door.tried", "nl", few), []);
}

#[test]
fn a_text_its_library_cannot_read_is_a_fault() {
    let long = "a".repeat(1 << 20);
    let found = faults("door.tried", "nl", &long);
    let [(FaultKind::Message, what)] = found.as_slice() else {
        panic!("{found:?}");
    };
    let why = "the library that shows it cannot read it: ";
    assert!(what.starts_with(why), "{what}");
}

#[test]
fn faults_of_the_settings_and_the_english_are_in_their_files() {
    let settings = "prefix = \"door\"\nsentences = [\"bell\", \"gone\"]\n\
                    [retired.\"shut\"]\nsince = \"1\"\nsuccessor = \"closed\"\n";
    let english = r#"[bell]
note = "On the bell."
message = "{$who} rang, {#b}{$why}"
arguments.who = { kind = "text", shown = "private", holds = "name" }
arguments.why = { kind = "text", shown = "public" }
"#;
    let beside = [("catalog.toml", settings)];
    let found = with("en.toml", english, &beside, |format, file| {
        format.faults(file).expect("it is read")
    });
    let found: Vec<(&str, &str, FaultKind, &str)> = found
        .iter()
        .map(|one| {
            let (path, fault) = (one.path.as_str(), &one.fault);
            (path, one.key.as_str(), fault.kind, fault.what.as_str())
        })
        .collect();
    let (en, set) = (
        "crates/door/messages/en.toml",
        "crates/door/messages/catalog.toml",
    );
    assert_eq!(
        found,
        [
            (
                en,
                "door.bell",
                FaultKind::Argument,
                "a stranger reads it in English, and $who is private"
            ),
            (
                en,
                "door.bell",
                FaultKind::Argument,
                "$why is a text, and says neither that it holds a name nor somebody else's words; a sentence of our own is a message, and the application's own words a phrase"
            ),
            (en, "door.bell", FaultKind::Message, "unpaired markup \"b\""),
            (
                set,
                "door.gone",
                FaultKind::Message,
                "`sentences` names the group, and no message is in it"
            ),
            (
                set,
                "door.shut",
                FaultKind::Message,
                "it names closed as said in its place, which leads to no message"
            ),
        ]
    );
}

#[test]
fn a_file_that_does_not_read_has_no_faults_to_say() {
    let beside = [("catalog.toml", SETTINGS)];
    with("en.toml", "[a", &beside, |format, file| {
        assert!(matches!(format.faults(file), Err(Error::Syntax { .. })));
        assert!(matches!(format.libraries(file), Err(Error::Syntax { .. })));
    });
}

#[test]
fn most_formats_ask_for_no_more_than_their_syntax() {
    let format = reef_formats::format(FormatId::Po).expect("it is a format");
    with("nl.toml", "", &[], |_, file| {
        assert_eq!(format.faults(file), Ok(vec![]));
        assert!(format.libraries(file).expect("there are none").is_empty());
    });
}
