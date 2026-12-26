//! The messages of `store` truth, a record for each sheet.

use lunarlight_store::{Kv as _, Record as _, RecordError, StoreError};
use lunarlight_testkit::{FakeKv, answered};
use reef_model::{Catalog, Entry, Key, Message, State, Syntax};
use reef_store::{Edit, Held, Kind, SheetError, Sheets, Space, Stored};
use reef_workflow::Sheet;

use crate::{held, locale, sheet};

fn at() -> Sheet {
    sheet("lang/nl.json")
}

fn sheets(kv: &FakeKv) -> Sheets<&FakeKv> {
    Sheets::new(kv, Space::new("app"))
}

fn edit(key: &str, was: Option<&Held>, now: Option<&Held>) -> Edit {
    Edit {
        key: Key::new(key),
        was: was.cloned(),
        now: now.cloned(),
    }
}

fn read(kv: &FakeKv) -> Result<Stored, RecordError> {
    answered(sheets(kv).read(&at())).unwrap()
}

fn write(kv: &FakeKv, edits: &[Edit]) -> Result<(), SheetError> {
    answered(sheets(kv).write(&at(), edits)).unwrap()
}

fn entry(key: &str, text: &str) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message::new(Syntax::Icu, text),
        description: Some("On the sign-in page".to_owned()),
        state: Some(State::new("reviewed")),
        references: vec!["src/a.vue:3".to_owned()],
    }
}

#[test]
fn a_message_is_held_whole_and_compared_by_its_fingerprint() {
    let entry = entry("a", "Hi {name}");
    let held = Held::of(&entry);
    assert_eq!(held.message, entry.message);
    assert_eq!(held.description, entry.description);
    let back = held.entry(Key::new("b"));
    assert_eq!(
        (back.key.as_str(), back.state, back.references.len()),
        ("b", None, 0)
    );
    let renamed = Held::of(&Entry {
        key: Key::new("z"),
        ..entry.clone()
    });
    assert_eq!(held.fingerprint(), renamed.fingerprint());
    let described = Held {
        description: None,
        ..held.clone()
    };
    assert_ne!(held.fingerprint(), described.fingerprint());
}

#[test]
fn a_catalog_is_stored_and_one_stored_sheet_edited_into_another() {
    let catalog = Catalog {
        path: "lang/nl.json".to_owned(),
        locale: locale("nl"),
        namespace: None,
        entries: vec![entry("b", "B"), entry("a", "A")],
    };
    let stored = Stored::of(&catalog);
    assert_eq!(
        stored.messages.keys().map(Key::as_str).collect::<Vec<_>>(),
        ["a", "b"]
    );
    let mut to = stored.clone();
    to.messages.remove(&Key::new("a"));
    to.messages.insert(Key::new("b"), held("B!"));
    to.messages.insert(Key::new("c"), held("C"));
    let edits = stored.edits(&to);
    let (a, b) = (
        &stored.messages[&Key::new("a")],
        &stored.messages[&Key::new("b")],
    );
    assert_eq!(
        edits,
        [
            edit("a", Some(a), None),
            edit("b", Some(b), Some(&held("B!"))),
            edit("c", None, Some(&held("C"))),
        ]
    );
    assert_eq!(stored.stale(&edits), Vec::<Key>::new());
    let mut made = stored.clone();
    made.apply(&edits);
    assert_eq!(made, to);
    assert_eq!(stored.edits(&stored), Vec::<Edit>::new());
}

#[test]
fn an_edit_knows_what_the_one_before_it_made() {
    let mut stored = Stored::default();
    stored.messages.insert(Key::new("a"), held("A"));
    let (a, b) = (held("A"), held("B"));
    let none: Vec<Key> = Vec::new();
    assert_eq!(
        stored.stale(&[edit("a", Some(&a), Some(&b)), edit("a", Some(&b), None)]),
        none
    );
    assert_eq!(
        stored.stale(&[edit("a", Some(&a), Some(&b)), edit("a", Some(&a), None)]),
        [Key::new("a")]
    );
    assert_eq!(
        stored.stale(&[edit("x", Some(&a), None), edit("x", Some(&a), None)]),
        [Key::new("x")]
    );
}

#[test]
fn messages_are_written_whole_or_not_at_all() {
    let kv = FakeKv::default();
    assert_eq!(read(&kv), Ok(Stored::default()));
    let (a, b) = (held("A"), held("B"));
    assert_eq!(
        write(&kv, &[edit("a", None, Some(&a)), edit("b", None, Some(&b))]),
        Ok(())
    );
    let written = read(&kv).unwrap();
    assert_eq!(written.messages.len(), 2);

    // Someone else wrote `b` since.
    let stale = [edit("a", Some(&a), Some(&b)), edit("b", None, Some(&a))];
    assert_eq!(
        write(&kv, &stale),
        Err(SheetError::Stale(vec![Key::new("b")]))
    );
    assert_eq!(read(&kv), Ok(written.clone()));

    // Nothing changes, and nothing is written.
    let key = Space::new("app").sheet(Kind::Sheet, &at());
    let stamp = || {
        answered(kv.get(&key))
            .unwrap()
            .unwrap()
            .map(|held| held.versionstamp)
    };
    let before = stamp();
    assert_eq!(write(&kv, &[edit("a", Some(&a), Some(&a))]), Ok(()));
    assert_eq!(stamp(), before);

    // The last message goes, and the record with it.
    assert_eq!(
        write(&kv, &[edit("a", Some(&a), None), edit("b", Some(&b), None)]),
        Ok(())
    );
    assert_eq!(stamp(), None);
}

#[test]
fn a_store_that_fails_or_holds_no_sheet_is_said_so() {
    let away = StoreError::unavailable("no answer");
    let kv = FakeKv::default();
    kv.fail_next(away.clone());
    assert_eq!(read(&kv), Err(RecordError::Store(away.clone())));
    kv.fail_next(away.clone());
    let failed = write(&kv, &[edit("a", None, Some(&held("A")))]);
    assert_eq!(failed, Err(SheetError::Store(RecordError::Store(away))));
    assert_eq!(
        failed.unwrap_err().to_string(),
        "the messages cannot be reached: the store could not be reached: no answer"
    );
    let stale = SheetError::Stale(vec![Key::new("a"), Key::new("b\n")]);
    assert_eq!(
        stale.to_string(),
        "`a`, `b\\n` changed since; nothing was written, so look at them as they are now"
    );

    let key = Space::new("app").sheet(Kind::Sheet, &at());
    answered(kv.set_if(&key, b"{\"messages\": 1}".to_vec(), None))
        .unwrap()
        .unwrap();
    let Err(RecordError::Unreadable(unfit)) = read(&kv) else {
        panic!("a sheet that is no sheet is read");
    };
    assert_eq!(
        unfit.reason(),
        "a sheet is not JSON as Reef writes one, at line 1 column 14"
    );
}

#[test]
fn a_sheet_that_holds_a_key_twice_is_refused() {
    let message = r#"{"key":"a","syntax":"plain","variants":[{"text":"A"}]}"#;
    let twice = format!(r#"{{"messages":[{message},{message}]}}"#);
    let refused = Stored::from_bytes(twice.as_bytes()).unwrap_err();
    assert_eq!(refused.reason(), "a sheet holds a key twice");
    let single = format!(r#"{{"messages":[{message}]}}"#);
    let stored = Stored::from_bytes(single.as_bytes()).unwrap();
    assert_eq!(stored.to_bytes().unwrap(), single.into_bytes());
}
