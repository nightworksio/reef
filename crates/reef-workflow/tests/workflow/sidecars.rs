//! What holds of every sidecar: a write touches only what changed.

use std::collections::BTreeMap;

use proptest::prelude::*;
use reef_model::{Key, State};
use reef_workflow::sidecar::encode;
use reef_workflow::{By, Change, Kept, Sidecar, Standing};

use crate::{at, fingerprint};

/// A few keys, so that changes meet records, with a context, a quote and
/// none, as JSON may have.
const KEYS: [&str; 7] = ["", "a", "b.c", "b\u{4}c", "d \"e\"", "f\ng", "zz"];

fn standings() -> impl Strategy<Value = Standing> {
    (
        prop::sample::select(vec!["machine", "reviewed", "approved", "outdated"]),
        prop::option::of(0..3_usize),
        prop::option::of(prop::sample::select(vec![
            By::Reef,
            By::Person("ana".to_owned()),
            By::Engine("deepl".to_owned()),
            By::Person(String::new()),
        ])),
        prop::option::of(0..2_000_000_000_i64),
    )
        .prop_map(|(state, source, by, second)| Standing {
            state: State::new(state),
            fingerprint: source.map(|source| fingerprint(&source.to_string())),
            by,
            at: second.map(at),
            author: None,
            text: None,
        })
}

fn records() -> impl Strategy<Value = BTreeMap<Key, Standing>> {
    prop::collection::btree_map(
        prop::sample::select(KEYS.to_vec()).prop_map(Key::new),
        standings(),
        0..KEYS.len(),
    )
}

/// Changes to keys, each to a standing or away.
fn changes() -> impl Strategy<Value = Vec<(Key, Option<Standing>)>> {
    prop::collection::vec(
        (
            prop::sample::select(KEYS.to_vec()).prop_map(Key::new),
            prop::option::of(standings()),
        ),
        0..6,
    )
}

/// The sidecar of `records`, as Reef writes one from nothing.
fn canonical(records: &BTreeMap<Key, Standing>) -> String {
    let puts: Vec<Change> = records
        .iter()
        .map(|(key, standing)| Change {
            key: key.clone(),
            was: Vec::new(),
            now: Some(standing.clone()),
        })
        .collect();
    Sidecar::parse("").unwrap().write(&puts)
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
    fn what_is_written_is_read_back(records in records()) {
        let text = canonical(&records);
        let kept = Sidecar::parse(&text).unwrap().kept();
        prop_assert_eq!(kept, Kept { standings: records, twice: BTreeMap::new() });
        // Unchanged, it is written as it was read.
        prop_assert_eq!(Sidecar::parse(&text).unwrap().write(&[]), text);
    }

    #[test]
    fn a_write_is_what_writing_from_nothing_gives(records in records(), changes in changes()) {
        let text = canonical(&records);
        let (after, changes) = made(&records, changes);
        let sidecar = Sidecar::parse(&text).unwrap();
        prop_assert_eq!(sidecar.kept().stale(&changes), Vec::<Key>::new());
        prop_assert_eq!(sidecar.write(&changes), canonical(&after));
    }

    #[test]
    fn a_write_keeps_every_line_it_does_not_change(
        records in records(),
        changes in changes(),
        windows in any::<bool>(),
        extra in prop::collection::vec(0..3_usize, KEYS.len()),
    ) {
        // A sidecar written by hand: more blank lines, and its own line ends.
        let newline = if windows { "\r\n" } else { "\n" };
        let mut text = String::new();
        for ((key, standing), extra) in records.iter().zip(&extra) {
            text.push_str(&newline.repeat(*extra));
            text.push_str(&encode(key, standing));
            text.push_str(newline);
        }
        let (after, changes) = made(&records, changes);
        let written = Sidecar::parse(&text).unwrap().write(&changes);
        let mut kept = Sidecar::parse(&written).unwrap().kept();
        prop_assert_eq!(&kept.standings, &after);
        let touched: Vec<&Key> = changes.iter().map(|change| &change.key).collect();
        // Every other key's line is there as it was, in the order it was.
        let lines = |text: &str| -> Vec<String> {
            text.split(newline)
                .filter(|line| !line.is_empty())
                .filter(|line| {
                    let kept = Sidecar::parse(line).unwrap().kept();
                    kept.standings.keys().all(|key| !touched.contains(&key))
                })
                .map(str::to_owned)
                .collect()
        };
        prop_assert_eq!(lines(&written), lines(&text));
        // A new line is written as the file writes its lines.
        prop_assert!(!windows || text.is_empty() || !written.replace("\r\n", "").contains('\n'));
        kept.apply(&[]);
    }
}
