use reef_model::{Key, State};

use super::*;
use crate::testing::{locale, plain, still};
use crate::unit::Origin;

fn memory() -> Memory {
    Memory::new(locale("en"), locale("nl"))
}

fn by(origin: Origin, key: &str) -> Provenance {
    Provenance {
        key: Some(Key::new(key)),
        ..Provenance::by(origin)
    }
}

fn human() -> Origin {
    Origin::Human(None)
}

#[test]
fn a_memory_knows_its_languages_and_its_file() {
    let memory = memory();
    assert_eq!(
        (memory.source().as_str(), memory.target().as_str()),
        ("en", "nl")
    );
    assert_eq!(memory.file_name(), "en-nl.jsonl");
    assert_eq!(memory.units(), []);
    assert_eq!(memory.compacted(), "");
}

#[test]
fn learning_answers_the_line_to_add_once() {
    let mut memory = memory();
    let clock = still("2026-12-05T10:00:00.75Z");
    let line = memory.learn(
        plain("Save"),
        Message::new(reef_model::Syntax::Icu, "Opslaan"),
        by(human(), "save"),
        &clock,
    );
    assert_eq!(
        line.as_deref(),
        Some(
            r#"{"source":"Save","target":"Opslaan","key":"save","origin":"human","at":"2026-12-05T10:00:00Z"}"#
        )
    );
    let later = still("2026-12-06T10:00:00Z");
    assert_eq!(
        memory.learn(plain("Save"), plain("Opslaan"), by(human(), "save"), &later),
        None
    );
    assert_eq!(memory.units().len(), 1);
    let corrected = memory.learn(plain("Save"), plain("Bewaren"), by(human(), "save"), &later);
    assert!(corrected.is_some_and(|line| line.contains("Bewaren")));
    assert_eq!(memory.units().len(), 1);
    assert_eq!(memory.units()[0].target, plain("Bewaren"));
}

#[test]
fn a_source_has_a_translation_per_key_and_without_one_per_translation() {
    let mut memory = memory();
    let clock = still("2026-12-05T10:00:00Z");
    memory.learn(plain("Open"), plain("Openen"), by(human(), "verb"), &clock);
    memory.learn(
        plain("Open"),
        plain("Geopend"),
        by(human(), "state"),
        &clock,
    );
    memory.learn(
        plain("Open"),
        plain("Open"),
        Provenance::by(human()),
        &clock,
    );
    memory.learn(
        plain("Open"),
        plain("Openen"),
        Provenance::by(human()),
        &clock,
    );
    assert_eq!(memory.units().len(), 4);
}

#[test]
fn a_file_is_read_line_by_line_and_a_later_line_replaces_an_earlier() {
    let text = [
        r#"{"source":"Save","target":"Opslaan","key":"save","origin":"engine:deepl","state":"machine","at":"2026-12-05T10:00:00Z"}"#,
        "",
        r#"{"source":"Save","target":"Bewaren","key":"save","origin":"human","state":"reviewed","at":"2026-12-06T10:00:00Z"}"#,
        r#"{"source":"Save","target":"Wegschrijven","key":"save","origin":"human","at":"2026-12-04T10:00:00Z"}"#,
        r#"{"source":"Cancel","target":"Annuleren","origin":"human","at":"2026-12-05T10:00:00Z"}"#,
    ]
    .join("\n");
    let memory = Memory::read(locale("en"), locale("nl"), "en-nl.jsonl", &text).unwrap();
    let targets: Vec<&str> = memory
        .units()
        .iter()
        .map(|unit| unit.target.variants[0].text.as_str())
        .collect();
    assert_eq!(targets, ["Bewaren", "Annuleren"]);
    assert_eq!(memory.units()[0].state, Some(State::new("reviewed")));
}

#[test]
fn lines_merged_from_two_branches_read_the_same_in_either_order() {
    let ours = r#"{"source":"Save","target":"Opslaan","key":"save","origin":"human","at":"2026-12-05T10:00:00Z"}"#;
    let theirs = r#"{"source":"Save","target":"Bewaren","key":"save","origin":"human","at":"2026-12-06T10:00:00Z"}"#;
    let read = |text: String| {
        Memory::read(locale("en"), locale("nl"), "en-nl.jsonl", &text)
            .unwrap()
            .compacted()
    };
    assert_eq!(
        read(format!("{ours}\n{theirs}\n")),
        read(format!("{theirs}\n{ours}\n"))
    );
}

#[test]
fn a_compacted_memory_is_sorted_and_reads_back_as_itself() {
    let mut memory = memory();
    let clock = still("2026-12-05T10:00:00Z");
    memory.learn(
        plain("Save"),
        plain("Opslaan"),
        Provenance::by(human()),
        &clock,
    );
    memory.learn(
        plain("Cancel"),
        plain("Annuleren"),
        Provenance::by(human()),
        &clock,
    );
    let compacted = memory.compacted();
    assert_eq!(
        compacted,
        concat!(
            r#"{"source":"Cancel","target":"Annuleren","origin":"human","at":"2026-12-05T10:00:00Z"}"#,
            "\n",
            r#"{"source":"Save","target":"Opslaan","origin":"human","at":"2026-12-05T10:00:00Z"}"#,
            "\n"
        )
    );
    let again = Memory::read(locale("en"), locale("nl"), "en-nl.jsonl", &compacted).unwrap();
    assert_eq!(again.compacted(), compacted);
}

#[test]
fn a_memory_with_a_broken_line_is_not_read() {
    let text = "{\"source\":\"Save\"}\nnot json\r\n";
    let errors = Memory::read(locale("en"), locale("nl"), "en-nl.jsonl", text).unwrap_err();
    assert_eq!(errors.file, "en-nl.jsonl");
    let lines: Vec<u32> = errors.mistakes.iter().map(|mistake| mistake.line).collect();
    assert_eq!(lines, [1, 2]);
}

#[test]
fn of_two_lines_at_the_same_time_the_later_one_counts() {
    let line = |target: &str| {
        format!(
            "{{\"source\":\"Save\",\"target\":\"{target}\",\"key\":\"save\",\"origin\":\"human\",\"at\":\"2026-12-05T10:00:00Z\"}}\n"
        )
    };
    let text = line("Opslaan") + &line("Bewaren");
    let memory = Memory::read(locale("en"), locale("nl"), "en-nl.jsonl", &text).unwrap();
    assert_eq!(memory.units().len(), 1);
    assert_eq!(memory.units()[0].target, plain("Bewaren"));
}

#[test]
fn the_texts_of_a_message_are_compared_as_one_with_a_mark_between_them() {
    let texts =
        ["One file", "Two FILES"].map(|text| Abstracted::of(text, reef_model::Syntax::Plain));
    let one: String = joined(&texts).into_iter().collect();
    assert_eq!(one, format!("one file{BETWEEN}two files"));
    assert_eq!(joined(&[]), Vec::<char>::new());
}
