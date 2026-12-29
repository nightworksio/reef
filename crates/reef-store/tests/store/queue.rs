//! The conflict queue: what only someone can decide, kept until they do.

use lunarlight_store::{Kv as _, Record as _, RecordError, StoreError};
use lunarlight_testkit::{FakeKv, answered};
use reef_model::{Key, State};
use reef_store::merge::Sides;
use reef_store::{Conflict, Kind, Listing, Mismatch, Queue, Queued, Settled, Space};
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
            standings: Box::default(),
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
fn a_standing_chosen_is_a_move_that_saw_what_the_conflict_kept() {
    let at = sheet("lang/nl/auth.php");
    let chosen = standing("approved", 9);
    let both = [&standing("machine", 1), &standing("reviewed", 2)];
    assert_eq!(
        twice(&at, "a").stand(chosen.clone()),
        Ok(change("a", &both, Some(&chosen)))
    );
    assert_eq!(
        disagree(&at, "a").stand(chosen.clone()),
        Ok(change("a", &[&standing("approved", 3)], Some(&chosen)))
    );
    assert_eq!(message(&at, "a").stand(chosen), Err(Mismatch));
    assert_eq!(
        Mismatch.to_string(),
        "a conflict of where a translation stands is settled with a standing, and one of a \
         message with a message"
    );
}

#[test]
fn a_conflict_is_said_in_one_line() {
    let said = |file: Option<&str>, store: Option<&str>| {
        let conflict = Conflict::Message {
            key: Key::new("a\nb"),
            sides: Sides {
                base: None,
                file: file.map(held),
                store: store.map(held),
            },
            standings: Box::new(Sides {
                store: Some(standing("approved", 1)),
                ..Sides::default()
            }),
        };
        conflict.to_string()
    };
    assert_eq!(
        said(Some("F"), None),
        "`a\\nb` changed in the file, and is gone from the store"
    );
    assert_eq!(
        said(None, Some("S")),
        "`a\\nb` is gone from the file, and changed in the store"
    );
    assert_eq!(
        said(Some("F"), Some("S")),
        "`a\\nb` says one thing in the file and another in the store"
    );
    assert_eq!(
        said(Some("F"), Some("F")),
        "`a\\nb` says the same, and stands at `untracked` by the file and at `approved` by the \
         store"
    );
    let at = sheet("lang/nl/auth.php");
    assert_eq!(
        twice(&at, "a").conflict.to_string(),
        "`a` was moved on two branches, to `machine` and `reviewed`; choose where it stands"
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
