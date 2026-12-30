//! What holds of every sync: nothing that conflicts with nothing is lost,
//! nothing moves twice, and one that is stopped is finished by the next.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use lunarlight_files::{FilesError, FilesErrorKind};
use lunarlight_testkit::Fails;
use proptest::prelude::*;
use reef_model::Key;
use reef_store::merge::{Holding, Sides, alike, merge, says_the_same};
use reef_store::{Conflict, Held, SyncedSheet};
use reef_workflow::{By, Standing};

use crate::rig::{Rig, below, dutch, holding, of};
use crate::{held, standing};

const KEYS: [&str; 4] = ["a", "b c", "d \"e\"", "z"];
const TEXTS: [&str; 3] = ["Aap", "Beer \"1\"", "Kat"];
const NL: &str = "lang/nl.json";

/// The messages of one side, by key.
type Texts = BTreeMap<&'static str, &'static str>;

fn texts() -> impl Strategy<Value = Texts> {
    let key = prop::sample::select(KEYS.to_vec());
    prop::collection::btree_map(key, prop::sample::select(TEXTS.to_vec()), 0..KEYS.len())
}

/// What a side makes of a message: nothing new, for none.
type Turn = Option<(Option<&'static str>, bool)>;

/// What each side makes of each key.
fn turns() -> impl Strategy<Value = Vec<(Turn, Turn)>> {
    let text = prop::option::of(prop::sample::select(TEXTS.to_vec()));
    let turn = prop::option::of((text, any::<bool>()));
    prop::collection::vec((turn.clone(), turn), KEYS.len())
}

/// A JSON catalog that says `texts`, laid out by hand: each line is indented
/// by `indent`, and has a space too many.
fn json(texts: &Texts, indent: &str) -> String {
    let mut text = "{\n".to_owned();
    for (at, (key, says)) in texts.iter().enumerate() {
        let comma = if at + 1 < texts.len() { "," } else { "" };
        let (key, says) = (serde_json::json!(key), serde_json::json!(says));
        writeln!(text, "{indent}{key} :  {says}{comma}").unwrap();
    }
    text + "}\n"
}

fn english() -> Texts {
    KEYS.into_iter().map(|key| (key, "Source")).collect()
}

/// A project synced once, which says `texts` on both sides.
fn synced(texts: &Texts) -> Rig {
    let rig = Rig::json(&json(&english(), "  "), &json(texts, "   "));
    rig.settle();
    rig
}

/// Makes the changes of `turns` to both sides: a text, or none, and, where it
/// says so, a record.
fn change(rig: &Rig, base: &Texts, turns: &[(Turn, Turn)]) {
    let nl = dutch(NL);
    let mut file = base.clone();
    for (key, (in_file, in_store)) in KEYS.into_iter().zip(turns) {
        if let Some((text, moves)) = in_file {
            match text {
                Some(text) => file.insert(key, text),
                None => file.remove(key),
            };
            let record = of(text.unwrap_or_default(), standing("reviewed", 5));
            rig.move_file(&nl, key, text.filter(|_| *moves).map(|_| &record));
        }
        if let Some((text, moves)) = in_store {
            rig.store(&nl, key, text.map(held));
            let record = of(text.unwrap_or_default(), standing("approved", 6));
            rig.move_store(&nl, key, text.filter(|_| *moves).map(|_| &record));
        }
    }
    rig.write(NL, &json(&file, "   "));
}

/// What the Dutch file says, by key.
fn says(rig: &Rig) -> BTreeMap<String, String> {
    serde_json::from_str(&rig.text(NL).unwrap()).unwrap()
}

/// A side of a merge.
fn side() -> impl Strategy<Value = Holding> {
    let standing = (
        prop::sample::select(vec!["machine", "outdated", "approved"]),
        prop::sample::select(vec![None, Some(By::Reef), Some(By::Unknown)]),
        0..3_i64,
    );
    let standing = standing.prop_map(|(state, by, at)| Standing {
        by,
        ..standing_at(state, at)
    });
    let held = prop::sample::select(TEXTS.to_vec()).prop_map(held);
    let key = prop::sample::select(KEYS.to_vec()).prop_map(Key::new);
    prop::collection::btree_map(key, (held, prop::option::of(standing)), 0..KEYS.len())
        .prop_map(|texts| holding(&texts))
}

fn standing_at(state: &str, at: i64) -> Standing {
    standing(state, at)
}

/// The key of a conflict, with its sides as the other side sees them.
fn seen(conflict: &Conflict, swapped: bool) -> (Key, Vec<Option<Held>>, Vec<Option<Standing>>) {
    let Conflict::Message {
        key,
        sides,
        standings,
    } = conflict.clone()
    else {
        panic!("a merge finds messages: {conflict:?}");
    };
    (key, turned(sides, swapped), turned(*standings, swapped))
}

fn turned<T>(sides: Sides<T>, swapped: bool) -> Vec<Option<T>> {
    let Sides { base, file, store } = sides;
    if swapped {
        vec![base, store, file]
    } else {
        vec![base, file, store]
    }
}

proptest! {
    #[test]
    fn a_catalog_merged_with_itself_is_itself(side in side(), texts in texts()) {
        let merged = merge(&side, &side, &side);
        prop_assert_eq!(&merged.settled, &side);
        prop_assert!(merged.conflicts.is_empty());

        // And its file the same bytes, however it is laid out.
        let text = json(&texts, "\t ");
        let rig = Rig::json(&json(&english(), "  "), &text);
        for _ in 0..2 {
            rig.settle();
            prop_assert_eq!(rig.text(NL).unwrap(), text.clone());
        }
    }

    #[test]
    fn sides_swapped_give_the_same_conflicts(base in side(), one in side(), other in side()) {
        let (this, that) = (merge(&base, &one, &other), merge(&base, &other, &one));
        let conflicts = |of: &[Conflict], swapped| -> Vec<_> {
            of.iter().map(|one| seen(one, swapped)).collect()
        };
        prop_assert_eq!(conflicts(&this.conflicts, false), conflicts(&that.conflicts, true));
        for key in KEYS.map(Key::new) {
            let ((a, stands), (b, stood)) = (this.settled.of(&key), that.settled.of(&key));
            prop_assert!(says_the_same(a.as_ref(), b.as_ref()));
            prop_assert!(alike(stands.as_ref(), stood.as_ref()), "{:?} {:?}", stands, stood);
        }
    }

    #[test]
    fn a_change_to_one_key_survives_and_nothing_else_moves(
        base in texts(),
        at in 0..KEYS.len(),
        text in prop::option::of(prop::sample::select(TEXTS.to_vec())),
        in_file in any::<bool>(),
    ) {
        let rig = synced(&base);
        let before = rig.text(NL).unwrap();
        let mut turns = vec![(None, None); KEYS.len()];
        let turn = Some((text, true));
        turns[at] = if in_file { (turn, None) } else { (None, turn) };
        change(&rig, &base, &turns);
        let written = rig.text(NL).unwrap();
        rig.settle();
        let key = KEYS[at];
        let wanted = text.map(str::to_owned);
        prop_assert_eq!(rig.stored(&dutch(NL), key), wanted.clone());
        prop_assert_eq!(says(&rig).get(key).cloned(), wanted);
        // Only the line of the key is written, with the comma before it.
        let after = rig.text(NL).unwrap();
        if in_file {
            prop_assert_eq!(&after, &written);
        }
        let name = serde_json::json!(key).to_string();
        let others = |text: &str| -> Vec<String> {
            let lines = text.lines().filter(|line| !line.contains(&name));
            lines.map(|line| line.trim_end_matches(',').to_owned()).collect()
        };
        prop_assert_eq!(others(&after), others(&before));
    }

    #[test]
    fn a_second_sync_changes_nothing_and_no_side_is_lost(base in texts(), turns in turns()) {
        let rig = synced(&base);
        change(&rig, &base, &turns);
        let nl = dutch(NL);
        let asked: Vec<[Option<String>; 2]> = KEYS
            .iter()
            .map(|key| [says(&rig).get(*key).cloned(), rig.stored(&nl, key)])
            .collect();
        rig.sync();
        let apart: Vec<Key> = rig.queued().iter().map(|one| one.conflict.key().clone()).collect();
        for (key, [file, store]) in KEYS.into_iter().zip(asked) {
            let now = [says(&rig).get(key).cloned(), rig.stored(&nl, key)];
            let was = base.get(key).map(|text| (*text).to_owned());
            if apart.contains(&Key::new(key)) {
                prop_assert_eq!(now, [file, store]);
                continue;
            }
            let wanted = if file == was { store } else { file };
            prop_assert_eq!(now, [wanted.clone(), wanted]);
        }
        let after = rig.all();
        let again = rig.sync();
        prop_assert!(again.sheets.iter().all(|one| one.to_file.is_empty() && one.to_store.is_empty()));
        prop_assert_eq!(rig.all(), after);
        if apart.is_empty() {
            prop_assert!(again.sheets.iter().all(SyncedSheet::is_unchanged));
        }
    }

    #[test]
    fn a_sync_stopped_between_any_two_writes_is_finished_by_the_next(
        base in texts(),
        turns in turns(),
        writes in 0..9_usize,
        file in prop::option::of(any::<bool>()),
    ) {
        let (whole, stopped) = (synced(&base), synced(&base));
        for rig in [&whole, &stopped] {
            change(rig, &base, &turns);
        }
        whole.sync();
        if let Some(sidecar) = file {
            let path = if sidecar { ".reef/state/nl/lang/nl.json.jsonl" } else { NL };
            let refused = FilesError::new(FilesErrorKind::Refused, &below(path), "no");
            stopped.files.fail_writes(&below(path), Fails::Once, refused);
        }
        stopped.stop_after(writes);
        stopped.sync();
        stopped.stop_after(usize::MAX);
        stopped.files.mend();
        let finished = stopped.sync();
        prop_assert!(finished.failed.is_empty());
        prop_assert_eq!(stopped.all(), whole.all());
    }
}

#[test]
fn records_are_alike_whenever_they_were_made() {
    let (one, later) = (standing_at("machine", 1), standing_at("machine", 9));
    assert!(alike(Some(&one), Some(&later)));
    assert!(alike(None, None));
    assert!(!alike(Some(&one), Some(&standing_at("approved", 1))));
    assert!(!alike(Some(&one), None) && !alike(None, Some(&one)));
}

#[test]
fn a_text_whose_record_was_not_written_yet_is_brought_as_one_nobody_looked_at() {
    let texts: Texts = [("a", "Aap")].into();
    let rig = synced(&texts);
    let nl = dutch(NL);
    let approved = of("Aap", standing("approved", 1));
    rig.move_store(&nl, "a", Some(&approved));
    rig.settle();
    // An edit was stopped between the message and its record.
    rig.store(&nl, "a", Some(held("Hond")));
    rig.settle();
    let [store, file] = rig.stand(&nl, "a").map(Option::unwrap);
    let untracked = rig.config.workflow.get(&nl.locale).untracked.clone();
    assert_ne!(untracked.as_str(), "approved");
    assert_eq!((&store.state, &file.state), (&untracked, &untracked));
    assert_eq!(store.text, of("Hond", approved).text);
    assert_eq!((store.by, store.author), (None, None));
    // One without any record is told of none, as its file says no state.
    rig.store(&nl, "z", Some(held("Zebra")));
    rig.settle();
    assert_eq!(rig.stand(&nl, "z"), [None, None]);
}
