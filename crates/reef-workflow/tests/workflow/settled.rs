//! What holds of every reconciliation: each translation stands somewhere or
//! is a conflict, and reconciling again moves nothing.

use std::collections::BTreeMap;
use std::time::Duration;

use lunarlight_clock::Clock;
use lunarlight_testkit::FakeClock;
use proptest::prelude::*;
use reef_config::Authority;
use reef_model::{Catalog, Entry, Key, Message, State, Syntax};
use reef_workflow::{By, Flow, Kept, Reconcile, Standing, StateTable, fingerprints};

use crate::tables::{po, xliff};
use crate::{at, config, fingerprint, locale};

const KEYS: [&str; 5] = ["a", "b", "c", "d", "e"];
const TEXTS: [&str; 3] = ["Hello", "Bye", "Yes"];
const STATES: [&str; 7] = [
    "missing", "outdated", "machine", "reviewed", "approved", "final", "legal",
];

fn standing() -> impl Strategy<Value = Standing> {
    (
        prop::sample::select(STATES.to_vec()),
        prop::option::of(prop::sample::select(TEXTS.to_vec())),
        any::<bool>(),
    )
        .prop_map(|(state, text, reef)| Standing {
            state: State::new(state),
            fingerprint: text.map(fingerprint),
            by: reef.then_some(By::Reef),
            author: None,
            text: None,
            at: Some(at(1)),
        })
}

/// A catalog in Dutch: for each key it has, the state its file says.
fn catalog() -> impl Strategy<Value = BTreeMap<&'static str, Option<&'static str>>> {
    prop::collection::btree_map(
        prop::sample::select(KEYS.to_vec()),
        prop::option::of(prop::sample::select(STATES.to_vec())),
        0..KEYS.len(),
    )
}

fn kept() -> impl Strategy<Value = Kept> {
    (
        prop::collection::btree_map(prop::sample::select(KEYS.to_vec()), standing(), 0..4),
        prop::collection::btree_map(
            prop::sample::select(KEYS.to_vec()),
            (standing(), standing()),
            0..2,
        ),
    )
        .prop_map(|(standings, twice)| {
            let mut kept = Kept::default();
            for (key, standing) in standings {
                kept.standings.insert(Key::new(key), standing);
            }
            for (key, (one, other)) in twice {
                if one != other {
                    kept.standings.remove(&Key::new(key));
                    kept.twice.insert(Key::new(key), vec![one, other]);
                }
            }
            kept
        })
}

fn entries(
    locale_tag: &str,
    states: &BTreeMap<&str, Option<&str>>,
    text: &dyn Fn(usize) -> String,
) -> Catalog {
    Catalog {
        path: "messages.po".to_owned(),
        locale: locale(locale_tag),
        namespace: None,
        entries: states
            .iter()
            .enumerate()
            .map(|(index, (key, state))| Entry {
                key: Key::new(*key),
                message: Message::new(Syntax::Plain, text(index)),
                description: None,
                state: state.map(State::new),
                references: Vec::new(),
            })
            .collect(),
    }
}

proptest! {
    #[test]
    fn reconciling_settles_every_translation_once(
        target in catalog(),
        kept in kept(),
        source in prop::collection::vec(prop::sample::select(TEXTS.to_vec()), KEYS.len()),
        authority in prop::sample::select(vec![Authority::File, Authority::Sidecar, Authority::Both]),
        table in 0..3_usize,
    ) {
        let config = config("[workflow]\npreset = \"standard\"\n\
             [[workflow.state]]\nid = \"legal\"\n\
             [[workflow.transition]]\nfrom = \"approved\"\nto = \"legal\"\nrole = \"admin\"\n");
        let (po, xliff) = (po(), xliff());
        let table: Option<&dyn StateTable> = match table {
            0 => None,
            1 => Some(&po),
            _ => Some(&xliff),
        };
        let reconcile = Reconcile { flow: Flow::of(&config, &locale("nl")), authority, table };
        let all: BTreeMap<&str, Option<&str>> = KEYS.iter().map(|key| (*key, None)).collect();
        let sources = fingerprints(&entries("en", &all, &|index| source[index].to_owned()));
        let catalog = entries("nl", &target, &|index| format!("{index}"));
        let clock = FakeClock::at(at(100));
        let first = reconcile.run(&catalog, &sources, &kept, &clock);

        // Every translation stands somewhere, or is a conflict, and no other
        // key is kept.
        for key in target.keys().map(|key| Key::new(*key)) {
            let conflict = first.conflicts.iter().any(|conflict| *conflict.key() == key);
            prop_assert!(first.standings.contains_key(&key) != conflict, "{key}");
            prop_assert!(!conflict || first.changes.iter().all(|change| change.key != key));
        }
        prop_assert_eq!(kept.stale(&first.changes), Vec::<Key>::new());
        let mut after = kept.clone();
        after.apply(&first.changes);
        for key in after.standings.keys().chain(after.twice.keys()) {
            prop_assert!(target.contains_key(key.as_str()), "{key}");
            let conflict = first.conflicts.iter().any(|conflict| conflict.key() == key);
            prop_assert!(conflict || first.standings.get(key) == after.standings.get(key));
        }

        // The file is written with the record: each state it is to say is
        // read back as the format reads it.
        let mut catalog = catalog;
        for entry in &mut catalog.entries {
            if let Some(state) = first.to_file.get(&entry.key) {
                let back = table.map_or_else(
                    || Some(state.clone()),
                    |table| table.round_trip(state).first().map(|back| (*back).clone()),
                );
                entry.state = back.or_else(|| entry.state.clone());
            }
        }

        // Later, nothing has moved, and nothing more is written.
        clock.advance(Duration::from_secs(60));
        prop_assert_eq!(clock.now(), at(160));
        let second = reconcile.run(&catalog, &sources, &after, &clock);
        prop_assert_eq!(&second.to_file, &BTreeMap::new());
        prop_assert_eq!(&second.changes, &vec![]);
        prop_assert_eq!(&second.standings, &first.standings);
        prop_assert_eq!(&second.conflicts, &first.conflicts);
    }
}
