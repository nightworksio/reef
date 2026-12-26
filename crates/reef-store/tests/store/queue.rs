//! The conflict queue: what only someone can decide, kept until they do.

use lunarlight_store::{Kv as _, Record as _, RecordError, StoreError};
use lunarlight_testkit::{FakeKv, answered};
use reef_model::{Key, State};
use reef_store::merge::{Side, Sides};
use reef_store::{
    Choice, Conflict, Edit, Kind, Listing, Mismatch, Queue, Queued, Resolution, Settled, Space,
};
use reef_workflow::{Conflict as Standings, Sheet};

use crate::{change, held, locale, sheet, standing};

fn queue(kv: &FakeKv) -> Queue<&FakeKv> {
    Queue::new(kv, Space::new("app"))
}

fn twice(at: &Sheet, key: &str) -> Queued {
    Queued {
        sheet: at.clone(),
        conflict: Conflict::State(Standings::Twice {
            key: Key::new(key),
            kept: vec![standing("machine", 1), standing("reviewed", 2)],
        }),
    }
}

fn disagree(at: &Sheet, key: &str) -> Queued {
    Queued {
        sheet: at.clone(),
        conflict: Conflict::State(Standings::Disagree {
            key: Key::new(key),
            kept: standing("approved", 3),
            file: State::new("fuzzy"),
        }),
    }
}

fn sides() -> Sides {
    Sides {
        base: Some(held("Base")),
        file: Some(held("File")),
        store: None,
    }
}

fn message(at: &Sheet, key: &str) -> Queued {
    Queued {
        sheet: at.clone(),
        conflict: Conflict::Message {
            key: Key::new(key),
            sides: sides(),
        },
    }
}

#[test]
fn each_conflict_is_kept_as_it_was_put_and_listed_in_order() {
    let kv = FakeKv::default();
    let queue = queue(&kv);
    let (auth, books) = (sheet("lang/nl/auth.php"), sheet("lang/nl/books.php"));
    let german = Sheet {
        locale: locale("de"),
        ..auth.clone()
    };
    let all = [
        message(&books, "a"),
        twice(&auth, "z"),
        disagree(&auth, "m"),
        twice(&german, "a"),
    ];
    for queued in &all {
        assert_eq!(answered(queue.put(queued)).unwrap(), Ok(()));
    }
    let listed = answered(queue.all()).unwrap().unwrap();
    assert_eq!(
        listed,
        Listing {
            queued: vec![
                twice(&german, "a"),
                disagree(&auth, "m"),
                twice(&auth, "z"),
                message(&books, "a"),
            ],
            unreadable: 0,
        }
    );
    let of_auth = answered(queue.of(&auth)).unwrap().unwrap();
    assert_eq!(of_auth.queued, [disagree(&auth, "m"), twice(&auth, "z")]);

    // A conflict found again replaces what was there for its key.
    answered(queue.put(&twice(&auth, "m"))).unwrap().unwrap();
    let of_auth = answered(queue.of(&auth)).unwrap().unwrap();
    assert_eq!(of_auth.queued, [twice(&auth, "m"), twice(&auth, "z")]);
}

#[test]
fn a_record_that_is_no_conflict_is_counted_and_left_alone() {
    let kv = FakeKv::default();
    let at = sheet("lang/nl/auth.php");
    let space = Space::new("app");
    let unreadable = [
        b"[]".to_vec(),
        br#"{"locale":"not a tag","path":"a","conflict":{"twice":{"key":"a","kept":[]}}}"#
            .to_vec(),
        br#"{"locale":"nl","path":"a","conflict":{"twice":{"key":"a","kept":["{"]}}}"#.to_vec(),
        // A line of another key's.
        format!(
            r#"{{"locale":"nl","path":"a","conflict":{{"disagree":{{"key":"a","kept":{},"file":"x"}}}}}}"#,
            serde_json::to_string(&reef_workflow::sidecar::encode(
                &Key::new("b"),
                &standing("machine", 1)
            ))
            .unwrap()
        )
        .into_bytes(),
    ];
    for (n, bytes) in unreadable.iter().enumerate() {
        let key = space.conflict(&at, &Key::new(n.to_string()));
        answered(kv.set_if(&key, bytes.clone(), None))
            .unwrap()
            .unwrap();
        assert!(Queued::from_bytes(bytes).is_err(), "{n}");
    }
    let queue = queue(&kv);
    answered(queue.put(&twice(&at, "t"))).unwrap().unwrap();
    let listed = answered(queue.all()).unwrap().unwrap();
    assert_eq!(
        (listed.queued, listed.unreadable),
        (vec![twice(&at, "t")], 4)
    );
    assert_eq!(space.all(Kind::Conflict), ["reef", "app", "conflict"]);
}

#[test]
fn a_choice_is_the_write_that_settles_its_conflict() {
    let at = sheet("lang/nl/auth.php");
    let chosen = standing("approved", 9);
    let both = [&standing("machine", 1), &standing("reviewed", 2)];
    assert_eq!(
        twice(&at, "a").resolve(Choice::Standing(chosen.clone())),
        Ok(Resolution::Ledger(change("a", &both, Some(&chosen))))
    );
    assert_eq!(
        disagree(&at, "a").resolve(Choice::Standing(chosen.clone())),
        Ok(Resolution::Ledger(change(
            "a",
            &[&standing("approved", 3)],
            Some(&chosen)
        )))
    );
    let edit = |now: Option<&str>| {
        Ok(Resolution::Sheet(Edit {
            key: Key::new("a"),
            was: None,
            now: now.map(held),
        }))
    };
    assert_eq!(
        message(&at, "a").resolve(Choice::Side(Side::File)),
        edit(Some("File"))
    );
    assert_eq!(
        message(&at, "a").resolve(Choice::Side(Side::Base)),
        edit(Some("Base"))
    );
    assert_eq!(
        message(&at, "a").resolve(Choice::Side(Side::Store)),
        edit(None)
    );
    assert_eq!(
        message(&at, "a").resolve(Choice::Message(Some(held("New")))),
        edit(Some("New"))
    );
    assert_eq!(
        message(&at, "a").resolve(Choice::Standing(chosen)),
        Err(Mismatch)
    );
    assert_eq!(
        twice(&at, "a").resolve(Choice::Side(Side::File)),
        Err(Mismatch)
    );
    assert_eq!(
        twice(&at, "a").resolve(Choice::Message(None)),
        Err(Mismatch)
    );
    assert_eq!(
        Mismatch.to_string(),
        "a conflict of where a translation stands is settled with a standing, and one of a \
         message with a message"
    );
}

#[test]
fn a_conflict_leaves_the_queue_only_as_it_was_seen() {
    let kv = FakeKv::default();
    let queue = queue(&kv);
    let at = sheet("lang/nl/auth.php");
    answered(queue.put(&twice(&at, "a"))).unwrap().unwrap();
    // A sync found it again, with other sides, after it was seen.
    answered(queue.put(&disagree(&at, "a"))).unwrap().unwrap();
    assert_eq!(
        answered(queue.settle(&twice(&at, "a"))).unwrap(),
        Ok(Settled::Moved(Box::new(disagree(&at, "a"))))
    );
    assert_eq!(
        answered(queue.settle(&disagree(&at, "a"))).unwrap(),
        Ok(Settled::Done)
    );
    assert_eq!(
        answered(queue.settle(&disagree(&at, "a"))).unwrap(),
        Ok(Settled::Gone)
    );
    assert_eq!(answered(queue.all()).unwrap(), Ok(Listing::default()));
}

#[test]
fn a_store_out_of_reach_is_said_so() {
    let away = StoreError::unavailable("no answer");
    let kv = FakeKv::default();
    let queue = queue(&kv);
    let at = sheet("lang/nl/auth.php");
    let out = Err(RecordError::Store(away.clone()));
    kv.fail_next(away.clone());
    assert_eq!(answered(queue.put(&twice(&at, "a"))).unwrap(), out.clone());
    kv.fail_next(away.clone());
    assert_eq!(
        answered(queue.all()).unwrap(),
        out.clone().map(|()| Listing::default())
    );
    kv.fail_next(away);
    assert_eq!(
        answered(queue.settle(&twice(&at, "a"))).unwrap(),
        out.map(|()| Settled::Gone)
    );
    assert_eq!(twice(&at, "k").conflict.key().as_str(), "k");
    assert_eq!(message(&at, "m").conflict.key().as_str(), "m");
}
