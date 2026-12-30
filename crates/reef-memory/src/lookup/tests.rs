use reef_model::{Key, Syntax, When};

use super::*;
use crate::testing::{instant, locale, plain, plurals, still};
use crate::unit::{Origin, Provenance};

fn memory(target: &str, pairs: &[(Message, Message)]) -> Memory {
    let mut memory = Memory::new(locale("en"), locale(target));
    let clock = still("2026-12-05T10:00:00Z");
    for (source, translation) in pairs {
        memory.learn(
            source.clone(),
            translation.clone(),
            Provenance::by(Origin::Human(None)),
            &clock,
        );
    }
    memory
}

fn texts(suggestions: &[Suggestion<'_>]) -> Vec<(u8, String)> {
    suggestions
        .iter()
        .map(|suggestion| {
            let text = suggestion
                .text
                .variants
                .iter()
                .map(|variant| variant.text.as_str());
            (
                suggestion.score.percent,
                text.collect::<Vec<_>>().join(" | "),
            )
        })
        .collect()
}

fn ask(memory: &Memory, query: &Message) -> Vec<(u8, String)> {
    texts(&memory.lookup(query, &Lookup::default()))
}

#[test]
fn the_preset_asks_for_three_of_70_percent_or_more() {
    assert_eq!(
        Lookup::default(),
        Lookup {
            minimum: 70,
            limit: 3,
            candidates: 50
        }
    );
}

#[test]
fn a_renamed_placeholder_is_found_and_put_back() {
    let memory = memory(
        "nl",
        &[(
            plain("Hello :name, welcome back"),
            plain("Hallo :name, welkom terug"),
        )],
    );
    assert_eq!(
        ask(&memory, &plain("Hello :name, welcome back")),
        [(100, "Hallo :name, welkom terug".to_owned())]
    );
    let found = memory.lookup(&plain("Hello :user, welcome back"), &Lookup::default());
    assert_eq!(
        texts(&found),
        [(99, "Hallo :user, welkom terug".to_owned())]
    );
    assert_eq!(
        found[0].score.to_string(),
        "99%: 0 edits in 21 characters, placeholders differ (-1)"
    );
    assert_eq!(found[0].notes, []);
    assert_eq!(found[0].unit.origin, Origin::Human(None));
}

#[test]
fn numbers_and_tags_are_put_back_too() {
    let memory = memory(
        "nl",
        &[(
            plain("Delete <b>3</b> files"),
            plain("<b>3</b> bestanden verwijderen"),
        )],
    );
    assert_eq!(
        ask(&memory, &plain("Delete <strong>12</strong> files")),
        [(98, "<strong>12</strong> bestanden verwijderen".to_owned())]
    );
}

#[test]
fn a_fuzzy_match_scores_by_its_edits_and_stays_above_the_minimum() {
    let memory = memory(
        "nl",
        &[
            (plain("Open the file"), plain("Open het bestand")),
            (plain("Open a file"), plain("Open een bestand")),
            (
                plain("Delete everything you have"),
                plain("Verwijder alles"),
            ),
        ],
    );
    assert_eq!(
        ask(&memory, &plain("Open the files")),
        [
            (92, "Open het bestand".to_owned()),
            (71, "Open een bestand".to_owned())
        ]
    );
    let strict = Lookup {
        minimum: 80,
        ..Lookup::default()
    };
    assert_eq!(
        texts(&memory.lookup(&plain("Open the files"), &strict)).len(),
        1
    );
    let one = Lookup {
        limit: 1,
        ..Lookup::default()
    };
    assert_eq!(
        texts(&memory.lookup(&plain("Open the files"), &one)).len(),
        1
    );
}

#[test]
fn of_two_alike_a_persons_comes_first_then_the_latest_and_a_text_comes_once() {
    let mut memory = Memory::new(locale("en"), locale("nl"));
    let at = |time: &str| still(time);
    let by = |origin: Origin, key: &str| Provenance {
        key: Some(Key::new(key)),
        ..Provenance::by(origin)
    };
    let engine = Origin::Engine("deepl".to_owned());
    memory.learn(
        plain("Save"),
        plain("Opslaan"),
        by(engine.clone(), "a"),
        &at("2026-12-05T10:00:00Z"),
    );
    memory.learn(
        plain("Save"),
        plain("Bewaren"),
        by(engine, "b"),
        &at("2026-12-07T10:00:00Z"),
    );
    memory.learn(
        plain("Save"),
        plain("Wegschrijven"),
        by(Origin::Human(None), "c"),
        &at("2026-12-01T10:00:00Z"),
    );
    memory.learn(
        plain("Save"),
        plain("Bewaren"),
        by(Origin::Import("x".to_owned()), "d"),
        &at("2026-12-01T10:00:00Z"),
    );
    let found = memory.lookup(&plain("Save"), &Lookup::default());
    assert_eq!(
        texts(&found),
        [
            (100, "Wegschrijven".to_owned()),
            (100, "Bewaren".to_owned()),
            (100, "Opslaan".to_owned()),
        ]
    );
    assert_eq!(found[1].unit.origin, Origin::Import("x".to_owned()));
    assert_eq!(found[2].unit.at, instant("2026-12-05T10:00:00Z"));
}

#[test]
fn plurals_are_compared_by_category_and_the_target_is_checked_for_its_own() {
    let source = plurals(
        Syntax::Plain,
        &[("one", "1 file"), ("other", ":count files")],
    );
    let polish = plurals(
        Syntax::Plain,
        &[
            ("one", "1 plik"),
            ("few", ":count pliki"),
            ("other", ":count pliku"),
        ],
    );
    let memory = memory("pl", &[(source, polish)]);
    let query = plurals(Syntax::Plain, &[("one", "1 file"), ("other", ":n files")]);
    let found = memory.lookup(&query, &Lookup::default());
    assert_eq!(
        texts(&found),
        [(99, "1 plik | :n pliki | :n pliku".to_owned())]
    );
    assert_eq!(found[0].notes, [Note::Plurals(vec!["many"])]);
    let other_order = plurals(Syntax::Plain, &[("other", ":n files"), ("one", "1 file")]);
    assert_eq!(ask(&memory, &other_order).len(), 1);
    let other_variants = plurals(Syntax::Plain, &[("few", "1 file"), ("other", ":n files")]);
    assert_eq!(ask(&memory, &other_variants), []);
    assert_eq!(ask(&memory, &plain(":n files")), []);
}

#[test]
fn an_icu_plural_has_its_variable_renamed() {
    let source = Message::new(Syntax::Icu, "{count, plural, one {# file} other {# files}}");
    let polish = Message::new(
        Syntax::Icu,
        "{count, plural, one {# plik} few {# pliki} many {# plików} other {# pliku}}",
    );
    let memory = memory("pl", &[(source, polish)]);
    let query = Message::new(Syntax::Icu, "{n, plural, one {# file} other {# files}}");
    assert_eq!(
        ask(&memory, &query),
        [(
            99,
            "{n, plural, one {# plik} few {# pliki} many {# plików} other {# pliku}}".to_owned()
        )]
    );
    assert_eq!(
        ask(
            &memory,
            &Message::new(Syntax::Plain, "{n, plural, one {# file} other {# files}}")
        ),
        []
    );
}

#[test]
fn a_placeholder_without_a_counterpart_is_noted() {
    let memory = memory(
        "nl",
        &[
            (plain("Hello :name"), plain("Hallo :name en :Name")),
            (plain("Signed in"), plain("Ingelogd")),
        ],
    );
    let found = memory.lookup(
        &plain("Hello"),
        &Lookup {
            minimum: 0,
            ..Lookup::default()
        },
    );
    let hello = found
        .iter()
        .find(|suggestion| suggestion.text.variants[0].text.starts_with("Hallo"))
        .unwrap();
    assert_eq!(
        hello.notes,
        [
            Note::Kept(":name".to_owned()),
            Note::Kept(":Name".to_owned())
        ]
    );
    let found = memory.lookup(
        &plain("Signed in as :user"),
        &Lookup {
            minimum: 0,
            ..Lookup::default()
        },
    );
    let signed = found
        .iter()
        .find(|suggestion| suggestion.text.variants[0].text == "Ingelogd")
        .unwrap();
    assert_eq!(signed.notes, [Note::Missing(":user".to_owned())]);
}

#[test]
fn another_syntax_or_other_variants_are_never_suggested() {
    let everything = Lookup {
        minimum: 0,
        ..Lookup::default()
    };
    let memory = memory(
        "nl",
        &[(plain("Save :n files"), plain("Sla :n bestanden op"))],
    );
    let icu = Message::new(Syntax::Icu, "Save :n files");
    assert_eq!(texts(&memory.lookup(&icu, &everything)), []);
    let two = plurals(
        Syntax::Plain,
        &[("one", "Save :n files"), ("other", "Save :n files")],
    );
    assert_eq!(texts(&memory.lookup(&two, &everything)), []);
}

#[test]
fn variants_by_something_else_than_a_count_need_no_plural_categories() {
    let device = |text: &str| reef_model::Variant {
        when: vec![When::Is {
            what: "device".to_owned(),
            value: "mac".to_owned(),
        }],
        text: text.to_owned(),
    };
    let source = Message {
        syntax: Syntax::Plain,
        variants: vec![device("Click")],
    };
    let target = Message {
        syntax: Syntax::Plain,
        variants: vec![device("Klik")],
    };
    let memory = memory("nl", &[(source.clone(), target)]);
    let found = memory.lookup(&source, &Lookup::default());
    assert_eq!(texts(&found), [(100, "Klik".to_owned())]);
    assert_eq!(found[0].notes, []);
}

/// The one suggestion, whatever it scores, and its notes.
fn only(source: &str, translation: &str, query: &str) -> (String, Vec<Note>) {
    let memory = memory("nl", &[(plain(source), plain(translation))]);
    let everything = Lookup {
        minimum: 0,
        ..Lookup::default()
    };
    let mut found = memory.lookup(&plain(query), &everything);
    assert_eq!(found.len(), 1, "{query}");
    let suggestion = found.remove(0);
    (suggestion.text.variants[0].text.clone(), suggestion.notes)
}

#[test]
fn a_placeholder_written_the_same_stays_with_itself() {
    assert_eq!(
        only(":from to :till", "Van :from tot :till", ":till to :from"),
        ("Van :from tot :till".to_owned(), vec![])
    );
    assert_eq!(
        only(":a and :b", ":a en :b", ":x and :a"),
        (":a en :x".to_owned(), vec![]),
        "the other one takes what is left"
    );
}

#[test]
fn a_slot_takes_the_place_of_one_of_its_own_kind() {
    assert_eq!(
        only(
            ":name has 3 files",
            ":name heeft 3 bestanden",
            "12 files of :user"
        ),
        (":user heeft 12 bestanden".to_owned(), vec![])
    );
    assert_eq!(
        only(":a, :a and :b", ":a en :b", ":x, :y and :z"),
        (":x en :z".to_owned(), vec![Note::Missing(":y".to_owned())]),
        "one the source has twice is written as the first of them"
    );
}

#[test]
fn only_a_placeholder_the_query_lacks_is_noted_as_kept() {
    assert_eq!(
        only("Hello", "<b>Hallo</b> 3", "Hello"),
        ("<b>Hallo</b> 3".to_owned(), vec![]),
        "a tag and a number are no placeholders"
    );
    assert_eq!(
        only("Hello", "Hallo :name", "Hello :name"),
        ("Hallo :name".to_owned(), vec![]),
        "the query has it too"
    );
}

#[test]
fn a_message_said_before_is_translated_as_its_own_key_was() {
    let mut memory = Memory::new(locale("en"), locale("nl"));
    let clock = still("2026-12-05T10:00:00Z");
    let mut learn = |source: &str, translation: &str, key: Option<&str>| {
        let provenance = Provenance {
            key: key.map(Key::new),
            ..Provenance::by(Origin::Human(None))
        };
        memory.learn(plain(source), plain(translation), provenance, &clock);
    };
    // More of one source than a lookup compares.
    for at in 0..60 {
        learn("Open", "Open", Some(&format!("menu.{at}")));
    }
    learn("Open", "Openen", Some("file.open"));
    learn("Close", "Sluiten", Some("file.close"));
    learn("Close", "Sluiten", None);
    learn("Hi :name", "Hoi", Some("hi.short"));
    learn("Hi :name", "Hoi :name", Some("hi.long"));
    let exact = |source: &str, key: &str| {
        let found = memory.exact(&plain(source), &Key::new(key));
        found.map(|found| found.text.variants[0].text.clone())
    };
    assert_eq!(exact("Open", "file.open").as_deref(), Some("Openen"));
    assert_eq!(exact("Open", "menu.3").as_deref(), Some("Open"));
    // Where others differ, which one this is, is not known.
    assert_eq!(exact("Open", "door.open"), None);
    assert_eq!(exact("Close", "door.close").as_deref(), Some("Sluiten"));
    // One with something to look at is no answer, and another's is not taken
    // in its place unseen.
    assert_eq!(exact("Hi :name", "hi.short"), None);
    assert_eq!(exact("Hi :name", "hi.long").as_deref(), Some("Hoi :name"));
    assert_eq!(exact("Hi :name", "hi.new"), None);
    assert_eq!(exact("Hi :user", "hi.long"), None);
    assert_eq!(exact("Shut", "file.close"), None);
}
