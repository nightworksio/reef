//! What people said of a message, and what was done to it.

use jiff::Timestamp;
use lunarlight_store::{Kv as _, RecordError};
use lunarlight_testkit::{FakeKv, answered};
use reef_model::Key;
use reef_store::{Comment, Event, Kind, Notes, Space};

use crate::sheet;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).expect("a time")
}

fn comment(by: &str, second: i64, text: &str) -> Comment {
    Comment {
        by: by.to_owned(),
        at: at(second),
        text: text.to_owned(),
    }
}

#[test]
fn what_is_said_of_a_message_is_kept_in_its_order() {
    let kv = FakeKv::default();
    let notes = Notes::new(&kv, Space::new("app"));
    let (auth, hello) = (sheet("lang/nl/auth.php"), Key::new("hello"));
    assert_eq!(
        answered(notes.comments(&auth, &hello)).unwrap(),
        Ok(Vec::new())
    );
    let (ana, bo) = (
        comment("ana", 1, "Too formal?"),
        comment("bo", 2, "Fine as it is."),
    );
    answered(notes.comment(&auth, &hello, ana.clone()))
        .unwrap()
        .unwrap();
    answered(notes.comment(&auth, &hello, bo.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(
        answered(notes.comments(&auth, &hello)).unwrap(),
        Ok(vec![ana, bo])
    );
    // Each message has its own, and its history is apart from them.
    assert_eq!(
        answered(notes.comments(&auth, &Key::new("bye"))).unwrap(),
        Ok(Vec::new())
    );
    assert_eq!(
        answered(notes.history(&auth, &hello)).unwrap(),
        Ok(Vec::new())
    );
    let key = Space::new("app").message(Kind::Comment, &auth, &hello);
    assert_eq!(
        key,
        ["reef", "app", "comment", "nl", "lang/nl/auth.php", "hello"]
    );
    let kept = answered(kv.get(&key)).unwrap().unwrap().unwrap();
    assert_eq!(
        String::from_utf8(kept.value).unwrap(),
        r#"[{"by":"ana","at":"1970-01-01T00:00:01Z","text":"Too formal?"},{"by":"bo","at":"1970-01-01T00:00:02Z","text":"Fine as it is."}]"#
    );
}

#[test]
fn what_was_done_to_a_message_is_kept_in_its_order() {
    let kv = FakeKv::default();
    let notes = Notes::new(&kv, Space::new("app"));
    let (auth, hello) = (sheet("lang/nl/auth.php"), Key::new("hello"));
    let written = Event {
        by: "engine:claude".to_owned(),
        at: at(1),
        state: "machine".to_owned(),
        wrote: true,
    };
    let reviewed = Event {
        by: "person:ana".to_owned(),
        at: at(2),
        state: "reviewed".to_owned(),
        wrote: false,
    };
    answered(notes.record(&auth, &hello, written.clone()))
        .unwrap()
        .unwrap();
    answered(notes.record(&auth, &hello, reviewed.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(
        answered(notes.history(&auth, &hello)).unwrap(),
        Ok(vec![written, reviewed])
    );
}

#[test]
fn notes_that_do_not_read_are_said_and_not_written_over() {
    let kv = FakeKv::default();
    let notes = Notes::new(&kv, Space::new("app"));
    let (auth, hello) = (sheet("lang/nl/auth.php"), Key::new("hello"));
    let key = Space::new("app").message(Kind::History, &auth, &hello);
    answered(kv.set_if(&key, b"{}".to_vec(), None))
        .unwrap()
        .unwrap();
    assert!(matches!(
        answered(notes.history(&auth, &hello)).unwrap(),
        Err(RecordError::Unreadable(_))
    ));
    let event = Event {
        by: "person:ana".to_owned(),
        at: at(1),
        state: "reviewed".to_owned(),
        wrote: false,
    };
    assert!(matches!(
        answered(notes.record(&auth, &hello, event)).unwrap(),
        Err(RecordError::Unreadable(_))
    ));
    assert_eq!(
        answered(kv.get(&key)).unwrap().unwrap().unwrap().value,
        b"{}"
    );
}
