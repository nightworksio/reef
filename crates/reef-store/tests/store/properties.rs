//! What holds of every record: it is read back as it was written, and the
//! store keeps what the sidecars keep, byte for byte.

use std::collections::BTreeMap;

use jiff::Timestamp;
use lunarlight_files::{Below, Files as _};
use lunarlight_store::{Kv as _, Record};
use lunarlight_testkit::{FakeFiles, FakeKv, answered};
use proptest::prelude::*;
use reef_model::{Key, Message, State, Syntax, Variant, When};
use reef_store::merge::{Side, Sides};
use reef_store::{Conflict, Held, Kind, Queued, Space, StoreLedger, Stored};
use reef_workflow::{By, Change, Conflict as Standings, Ledger, Sidecars, Standing};

use crate::{locale, sheet};

/// A few keys, so that changes meet records, with what JSON escapes.
const KEYS: [&str; 6] = ["", "a", "b.c", "d \"e\"", "f\ng", "zz"];

fn keys() -> impl Strategy<Value = Key> {
    prop::sample::select(KEYS.to_vec()).prop_map(Key::new)
}

fn texts() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "",
        "Hallo",
        "{count, plural, one {#} other {#}}",
        "a\nb \"c\"",
    ])
    .prop_map(str::to_owned)
}

fn whens() -> impl Strategy<Value = When> {
    prop_oneof![
        texts().prop_map(When::Plural),
        texts().prop_map(When::Ordinal),
        (
            prop::option::of(any::<i64>()),
            prop::option::of(any::<i64>())
        )
            .prop_map(|(from, to)| When::Count { from, to }),
        (texts(), texts()).prop_map(|(what, value)| When::Is { what, value }),
    ]
}

fn any_held() -> impl Strategy<Value = Held> {
    let syntax = prop::sample::select(vec![Syntax::Plain, Syntax::Icu, Syntax::Mf2]);
    let variant = (prop::collection::vec(whens(), 0..3), texts())
        .prop_map(|(when, text)| Variant { when, text });
    (
        syntax,
        prop::collection::vec(variant, 1..3),
        prop::option::of(texts()),
    )
        .prop_map(|(syntax, variants, description)| Held {
            message: Message { syntax, variants },
            description,
        })
}

fn standings() -> impl Strategy<Value = Standing> {
    (
        prop::sample::select(vec!["machine", "reviewed", "approved"]),
        prop::option::of(prop::sample::select(vec![
            By::Reef,
            By::Person("ana".to_owned()),
            By::Engine("deepl".to_owned()),
        ])),
        prop::option::of(0..2_000_000_000_i64),
    )
        .prop_map(|(state, by, second)| Standing {
            state: State::new(state),
            fingerprint: None,
            by,
            at: second.map(|second| Timestamp::from_second(second).unwrap()),
            author: None,
            text: None,
        })
}

fn conflicts() -> impl Strategy<Value = Conflict> {
    prop_oneof![
        (keys(), prop::collection::vec(standings(), 2..4))
            .prop_map(|(key, kept)| Conflict::State(Standings::Twice { key, kept })),
        (keys(), standings(), texts()).prop_map(|(key, kept, file)| {
            Conflict::State(Standings::Disagree {
                key,
                kept,
                file: State::new(file),
            })
        }),
        (
            keys(),
            (
                prop::option::of(any_held()),
                prop::option::of(any_held()),
                prop::option::of(any_held())
            ),
            (
                prop::option::of(standings()),
                prop::option::of(standings()),
                prop::option::of(standings())
            )
        )
            .prop_map(|(key, held, stand)| Conflict::Message {
                key,
                sides: Sides {
                    base: held.0,
                    file: held.1,
                    store: held.2
                },
                standings: Box::new(Sides {
                    base: stand.0,
                    file: stand.1,
                    store: stand.2
                }),
            }),
    ]
}

/// `records` with `changes` made, and the changes as a writer that knew
/// what was there makes them.
fn made(
    records: &BTreeMap<Key, Standing>,
    changes: Vec<(Key, Option<Standing>)>,
) -> (BTreeMap<Key, Standing>, Vec<Change>) {
    let mut after = records.clone();
    let mut made = Vec::new();
    for (key, now) in changes {
        let was = after.get(&key).cloned().into_iter().collect();
        match &now {
            Some(now) => after.insert(key.clone(), now.clone()),
            None => after.remove(&key),
        };
        made.push(Change { key, was, now });
    }
    (after, made)
}

proptest! {
    #[test]
    fn a_sheet_is_read_back_as_it_was_written(
        messages in prop::collection::btree_map(keys(), any_held(), 0..KEYS.len()),
    ) {
        let stored = Stored { messages };
        let bytes = stored.to_bytes().unwrap();
        prop_assert_eq!(Stored::from_bytes(&bytes).unwrap(), stored);
    }

    #[test]
    fn a_conflict_is_read_back_as_it_was_written(
        conflict in conflicts(),
        tag in prop::sample::select(vec!["nl", "pt-BR", "zh-Hant"]),
    ) {
        let queued = Queued {
            sheet: reef_workflow::Sheet { path: "lang/x.json".to_owned(), locale: locale(tag) },
            conflict,
        };
        let bytes = queued.to_bytes().unwrap();
        prop_assert_eq!(Queued::from_bytes(&bytes).unwrap(), queued);
    }

    #[test]
    fn the_store_keeps_what_the_sidecars_keep_byte_for_byte(
        records in prop::collection::btree_map(keys(), standings(), 0..KEYS.len()),
        changes in prop::collection::vec((keys(), prop::option::of(standings())), 0..6),
    ) {
        let at = sheet("lang/nl/auth.php");
        let (kv, files) = (FakeKv::default(), FakeFiles::new());
        let store = StoreLedger::new(&kv, Space::new("app"));
        let sidecars = Sidecars::new(".reef/state", &files);
        let (_, first) = made(&BTreeMap::new(), records.clone().into_iter().map(|(k, s)| (k, Some(s))).collect());
        let (_, then) = made(&records, changes);
        for changes in [first, then] {
            prop_assert_eq!(answered(store.write(&at, &changes)).unwrap(), Ok(()));
            prop_assert_eq!(answered(sidecars.write(&at, &changes)).unwrap(), Ok(()));
            let kept = answered(store.read(&at)).unwrap().unwrap();
            prop_assert_eq!(kept, answered(sidecars.read(&at)).unwrap().unwrap());
            let key = Space::new("app").sheet(Kind::Ledger, &at);
            let held = answered(kv.get(&key)).unwrap().unwrap().map(|held| held.value);
            let path = Below::new(".reef/state/nl/lang/nl/auth.php.jsonl").unwrap();
            prop_assert_eq!(held, answered(files.read(&path, u64::MAX)).unwrap().unwrap());
        }
    }
}

#[test]
fn every_kind_of_record_has_a_key_of_its_own() {
    let space = Space::new("app");
    let at = sheet("lang/nl.json");
    let keys: Vec<Vec<String>> = [Kind::Ledger, Kind::Sheet, Kind::Base, Kind::Conflict]
        .into_iter()
        .map(|kind| space.sheet(kind, &at))
        .collect();
    let kinds: Vec<&str> = keys.iter().map(|key| key[2].as_str()).collect();
    assert_eq!(kinds, ["ledger", "sheet", "base", "conflict"]);
    assert_eq!(
        space.conflict(&at, &Key::new("a")),
        ["reef", "app", "conflict", "nl", "lang/nl.json", "a"]
    );
    assert_eq!(space.project(), "app");
    let sides = Sides {
        base: Some(crate::held("B")),
        ..Sides::default()
    };
    assert_eq!(sides.get(Side::Base), Some(&crate::held("B")));
    assert_eq!(
        (sides.get(Side::File), sides.get(Side::Store)),
        (None, None)
    );
}
