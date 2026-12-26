//! Where each translation stands, from the record, the catalog and its source.

use std::collections::BTreeMap;

use jiff::Timestamp;
use lunarlight_testkit::FakeClock;
use reef_config::{Authority, Config};
use reef_model::{Catalog, Entry, Fingerprint, Key, Message, State, Syntax};
use reef_workflow::{
    By, Change, Conflict, Flow, Found, Kept, Reconcile, Reconciled, Standing, StateTable,
    fingerprints,
};

use crate::tables::{po, xliff};
use crate::{at, config, fingerprint, locale};

/// When the catalog is reconciled.
const NOW: i64 = 1_000;

/// A catalog in `locale` of `entries`: a key, its text and the state its file
/// says.
fn catalog(tag: &str, entries: &[(&str, &str, Option<&str>)]) -> Catalog {
    Catalog {
        path: format!("locale/{tag}.po"),
        locale: locale(tag),
        namespace: None,
        entries: entries
            .iter()
            .map(|(key, text, state)| Entry {
                key: Key::new(*key),
                message: Message::new(Syntax::Plain, *text),
                description: None,
                state: state.map(State::new),
                references: Vec::new(),
            })
            .collect(),
    }
}

/// The source: `a` says `Hello`, `b` says `Bye` and `c` says `Yes`.
fn sources() -> BTreeMap<Key, Fingerprint> {
    fingerprints(&catalog(
        "en",
        &[("a", "Hello", None), ("b", "Bye", None), ("c", "Yes", None)],
    ))
}

fn recorded(state: &str, source: &str, by: Option<By>) -> Standing {
    Standing {
        state: State::new(state),
        fingerprint: Some(fingerprint(source)),
        by,
        at: Some(at(1)),
        author: None,
        text: None,
    }
}

fn kept(records: &[(&str, &Standing)]) -> Kept {
    let mut kept = Kept::default();
    for (key, standing) in records {
        kept.standings.insert(Key::new(*key), (*standing).clone());
    }
    kept
}

/// Reconciles `target` with `kept`, under `authority` and `table`.
fn reconcile(
    config: &Config,
    authority: Authority,
    table: Option<&dyn StateTable>,
    target: &Catalog,
    kept: &Kept,
) -> Reconciled {
    let reconcile = Reconcile {
        flow: Flow::of(config, &locale("nl")),
        authority,
        table,
    };
    let clock = FakeClock::at(now());
    reconcile.run(target, &sources(), kept, &clock)
}

fn now() -> Timestamp {
    at(NOW)
}

/// A standing made now, of the source `text`, translated as `translation`
/// by no one known.
fn fresh(state: &str, text: &str, translation: &str) -> Standing {
    Standing {
        state: State::new(state),
        fingerprint: Some(fingerprint(text)),
        by: None,
        author: None,
        text: Some(written(translation)),
        at: Some(now()),
    }
}

/// What a record keeps of the translation `text`.
fn written(text: &str) -> Fingerprint {
    Fingerprint::of_message(&Message::new(Syntax::Plain, text))
}

fn key(text: &str) -> Key {
    Key::new(text)
}

fn state(id: &str) -> State {
    State::new(id)
}

fn ana() -> By {
    By::Person("ana".to_owned())
}

#[test]
fn a_record_that_still_holds_is_left_as_it_is() {
    let config = config("");
    let reviewed = recorded("reviewed", "Hello", Some(ana()));
    let target = catalog("nl", &[("a", "Hallo", None)]);
    let reconciled = reconcile(
        &config,
        Authority::Sidecar,
        None,
        &target,
        &kept(&[("a", &reviewed)]),
    );
    assert_eq!(
        reconciled,
        Reconciled {
            standings: BTreeMap::from([(key("a"), reviewed)]),
            ..Reconciled::default()
        }
    );
}

#[test]
fn a_translation_without_a_record_waits_in_the_workflows_untracked_state() {
    let config = config("");
    let target = catalog("nl", &[("a", "Hallo", None), ("z", "Oud", None)]);
    let reconciled = reconcile(&config, Authority::Sidecar, None, &target, &Kept::default());
    let machine = fresh("machine", "Hello", "Hallo");
    // A key the source does not have has no fingerprint to keep.
    let orphan = Standing {
        fingerprint: None,
        ..fresh("machine", "", "Oud")
    };
    assert_eq!(
        reconciled.standings,
        BTreeMap::from([(key("a"), machine.clone()), (key("z"), orphan.clone())])
    );
    assert_eq!(
        reconciled.changes,
        [
            Change {
                key: key("a"),
                was: Vec::new(),
                now: Some(machine)
            },
            Change {
                key: key("z"),
                was: Vec::new(),
                now: Some(orphan)
            },
        ]
    );
    let untracked = |text: &str| Found::Untracked {
        key: key(text),
        state: state("machine"),
    };
    assert_eq!(reconciled.found, [untracked("a"), untracked("z")]);

    // A project that trusts what it had sets so.
    let trusting = crate::config("[workflow]\nuntracked = \"approved\"\n");
    let reconciled = reconcile(
        &trusting,
        Authority::Sidecar,
        None,
        &target,
        &Kept::default(),
    );
    assert_eq!(reconciled.standings[&key("a")].state, state("approved"));
}

#[test]
fn a_changed_source_outdates_its_translation() {
    let config = config("");
    let reviewed = recorded("reviewed", "Hi", Some(ana()));
    let target = catalog("nl", &[("a", "Hoi", None)]);
    let reconciled = reconcile(
        &config,
        Authority::Sidecar,
        None,
        &target,
        &kept(&[("a", &reviewed)]),
    );
    let outdated = Standing {
        state: state("outdated"),
        fingerprint: Some(fingerprint("Hi")),
        by: Some(By::Reef),
        author: Some(ana()),
        text: None,
        at: Some(now()),
    };
    assert_eq!(reconciled.standings[&key("a")], outdated);
    assert_eq!(
        reconciled.changes,
        [Change {
            key: key("a"),
            was: vec![reviewed],
            now: Some(outdated.clone())
        }]
    );
    assert_eq!(
        reconciled.found,
        [Found::Outdated {
            key: key("a"),
            was: state("reviewed"),
            now: state("outdated")
        }]
    );
    // Once outdated, it stays so, and nothing more is written.
    let again = reconcile(
        &config,
        Authority::Sidecar,
        None,
        &target,
        &kept(&[("a", &outdated)]),
    );
    assert_eq!((again.changes, again.found), (vec![], vec![]));
}

#[test]
fn the_record_of_a_key_the_catalog_lost_is_pruned_and_said_so() {
    let config = config("");
    let (a, b, b2) = (
        recorded("reviewed", "Hello", Some(ana())),
        recorded("machine", "Bye", None),
        recorded("approved", "Bye", Some(ana())),
    );
    let mut kept = kept(&[("a", &a), ("c", &a)]);
    kept.twice.insert(key("b"), vec![b.clone(), b2.clone()]);
    let target = catalog("nl", &[]);
    let reconciled = reconcile(&config, Authority::Sidecar, None, &target, &kept);
    assert!(reconciled.standings.is_empty());
    assert_eq!(
        reconciled.changes,
        [
            Change {
                key: key("a"),
                was: vec![a.clone()],
                now: None
            },
            Change {
                key: key("b"),
                was: vec![b.clone(), b2.clone()],
                now: None
            },
            Change {
                key: key("c"),
                was: vec![a.clone()],
                now: None
            },
        ]
    );
    assert_eq!(
        reconciled.found,
        [
            Found::Pruned {
                key: key("a"),
                kept: vec![a.clone()]
            },
            Found::Pruned {
                key: key("b"),
                kept: vec![b, b2]
            },
            Found::Pruned {
                key: key("c"),
                kept: vec![a]
            },
        ]
    );
}

#[test]
fn a_key_two_branches_moved_is_a_conflict_and_nothing_is_changed() {
    let config = config("");
    let (b, b2) = (
        recorded("machine", "Bye", None),
        recorded("approved", "Bye", Some(ana())),
    );
    let mut kept = Kept::default();
    kept.twice.insert(key("b"), vec![b.clone(), b2.clone()]);
    let target = catalog("nl", &[("b", "Doei", None)]);
    let reconciled = reconcile(&config, Authority::Sidecar, None, &target, &kept);
    assert_eq!(
        reconciled,
        Reconciled {
            conflicts: vec![Conflict::Twice {
                key: key("b"),
                kept: vec![b, b2]
            }],
            ..Reconciled::default()
        }
    );
}

#[test]
fn where_the_file_wins_the_record_follows_a_move_made_in_it() {
    let config = config("");
    // Ana wrote `Hallo` in Reef, and the record keeps it.
    let reviewed = Standing {
        text: Some(written("Hallo")),
        ..recorded("reviewed", "Hello", Some(ana()))
    };
    let (b, c) = (
        recorded("reviewed", "Bye", Some(ana())),
        recorded("reviewed", "Yes", Some(ana())),
    );
    let records = kept(&[("a", &reviewed), ("b", &b), ("c", &c)]);
    // Someone made `a` fuzzy in their PO editor. PO says `reviewed` as
    // `translated`, which it reads as `approved`, so `b` was not moved.
    let target = catalog(
        "nl",
        &[
            ("a", "Hallo", Some("machine")),
            ("b", "Doei", Some("approved")),
            ("c", "Ja", None),
        ],
    );
    let po = po();
    let reconciled = reconcile(&config, Authority::File, Some(&po), &target, &records);
    // Who moved it in the file is not known; who wrote it still is.
    let followed = Standing {
        state: state("machine"),
        by: None,
        author: Some(ana()),
        text: Some(written("Hallo")),
        at: Some(now()),
        ..reviewed.clone()
    };
    assert_eq!(reconciled.standings[&key("a")], followed);
    assert_eq!(reconciled.standings[&key("b")], b);
    assert_eq!(reconciled.standings[&key("c")], c);
    assert_eq!(
        reconciled.changes,
        [Change {
            key: key("a"),
            was: vec![reviewed],
            now: Some(followed)
        }]
    );
    assert_eq!(
        reconciled.found,
        [Found::Followed {
            key: key("a"),
            was: state("reviewed"),
            now: state("machine")
        }]
    );
}

#[test]
fn the_record_keeps_what_the_file_cannot_say() {
    let config = config(
        "[workflow]\npreset = \"standard\"\n[[workflow.state]]\nid = \"legal\"\n\
         [[workflow.transition]]\nfrom = \"approved\"\nto = \"legal\"\nrole = \"admin\"\n",
    );
    let reviewed = recorded("reviewed", "Hello", Some(ana()));
    let legal = recorded("legal", "Bye", Some(ana()));
    let records = kept(&[("a", &reviewed), ("b", &legal)]);
    let po = po();
    // PO says `reviewed` as `translated`, which it reads as `approved`. It
    // cannot say `legal` at all, so the file keeps what it said before.
    let target = catalog(
        "nl",
        &[
            ("a", "Hallo", Some("approved")),
            ("b", "Doei", Some("machine")),
        ],
    );
    let reconciled = reconcile(&config, Authority::Both, Some(&po), &target, &records);
    assert_eq!(reconciled.standings[&key("a")], reviewed);
    assert_eq!(reconciled.standings[&key("b")], legal);
    assert_eq!((reconciled.changes, reconciled.conflicts), (vec![], vec![]));
}

#[test]
fn a_file_that_says_another_state_than_the_record_is_a_conflict() {
    let config = config("");
    let reviewed = recorded("reviewed", "Hello", Some(ana()));
    let records = kept(&[("a", &reviewed)]);
    // Someone made the message fuzzy in their PO editor.
    let target = catalog("nl", &[("a", "Hallo", Some("machine"))]);
    let po = po();
    let reconciled = reconcile(&config, Authority::Both, Some(&po), &target, &records);
    assert_eq!(
        reconciled,
        Reconciled {
            conflicts: vec![Conflict::Disagree {
                key: key("a"),
                kept: reviewed.clone(),
                file: state("machine"),
            }],
            ..Reconciled::default()
        }
    );
    // Without a table, only the same state agrees.
    let reconciled = reconcile(&config, Authority::Both, None, &target, &records);
    assert_eq!(reconciled.conflicts.len(), 1);
}

#[test]
fn a_translation_without_a_record_takes_the_state_its_file_says() {
    let config = config("");
    let target = catalog(
        "nl",
        &[("a", "Hallo", Some("approved")), ("b", "Doei", None)],
    );
    let po = po();
    let reconciled = reconcile(
        &config,
        Authority::Both,
        Some(&po),
        &target,
        &Kept::default(),
    );
    assert_eq!(
        reconciled.standings[&key("a")],
        fresh("approved", "Hello", "Hallo")
    );
    assert_eq!(
        reconciled.standings[&key("b")],
        fresh("machine", "Bye", "Doei")
    );
    assert_eq!(
        reconciled.found,
        [
            Found::Read {
                key: key("a"),
                state: state("approved")
            },
            Found::Untracked {
                key: key("b"),
                state: state("machine")
            },
        ]
    );
}

#[test]
fn where_the_record_wins_a_file_that_says_otherwise_is_behind() {
    let config = config("");
    let reviewed = recorded("reviewed", "Hello", Some(ana()));
    let target = catalog(
        "nl",
        &[
            ("a", "Hallo", Some("machine")),
            ("b", "Doei", Some("approved")),
        ],
    );
    let po = po();
    let reconciled = reconcile(
        &config,
        Authority::Sidecar,
        Some(&po),
        &target,
        &kept(&[("a", &reviewed)]),
    );
    assert_eq!(reconciled.standings[&key("a")], reviewed);
    // Without a record, the file's state is not read either.
    assert_eq!(
        reconciled.standings[&key("b")],
        fresh("machine", "Bye", "Doei")
    );
    assert_eq!(
        reconciled.found,
        [
            Found::Behind {
                key: key("a"),
                file: state("machine"),
                kept: state("reviewed")
            },
            Found::Untracked {
                key: key("b"),
                state: state("machine")
            },
            Found::Behind {
                key: key("b"),
                file: state("approved"),
                kept: state("machine")
            },
        ]
    );
}

#[test]
fn a_state_the_workflow_does_not_have_is_passed_over() {
    let config = config("[workflow]\npreset = \"simple\"\n");
    let target = catalog("nl", &[("a", "Hallo", Some("approved"))]);
    let po = po();
    let reconciled = reconcile(
        &config,
        Authority::File,
        Some(&po),
        &target,
        &Kept::default(),
    );
    assert_eq!(
        reconciled.standings[&key("a")],
        fresh("done", "Hello", "Hallo")
    );
    assert_eq!(
        reconciled.found,
        [
            Found::Foreign {
                key: key("a"),
                state: state("approved")
            },
            Found::Untracked {
                key: key("a"),
                state: state("done")
            },
        ]
    );
}

#[test]
fn a_key_the_catalog_has_twice_is_taken_once() {
    let target = catalog("en", &[("a", "Hello", None), ("a", "Other", None)]);
    assert_eq!(fingerprints(&target)[&key("a")], fingerprint("Hello"));
    let config = config("");
    let reconciled = reconcile(&config, Authority::Sidecar, None, &target, &Kept::default());
    assert_eq!(reconciled.standings.len(), 1);
}

#[test]
fn what_reconciling_found_says_what_happened_and_to_which_key() {
    let reviewed = recorded("reviewed", "Hello", Some(ana()));
    let found = [
        (
            Found::Untracked {
                key: key("a"),
                state: state("machine"),
            },
            "`a` had no record, and is recorded as `machine`",
        ),
        (
            Found::Read {
                key: key("a"),
                state: state("approved"),
            },
            "`a` had no record, and is recorded as `approved`, as its file says",
        ),
        (
            Found::Outdated {
                key: key("a"),
                was: state("reviewed"),
                now: state("outdated"),
            },
            "the source of `a` changed, so it moved from `reviewed` to `outdated`",
        ),
        (
            Found::Pruned {
                key: key("a"),
                kept: vec![reviewed.clone()],
            },
            "`a` is no longer in the catalog, and its record is removed",
        ),
        (
            Found::Followed {
                key: key("a"),
                was: state("reviewed"),
                now: state("approved"),
            },
            "the file moved `a` from `reviewed` to `approved`, and the record follows it",
        ),
        (
            Found::Behind {
                key: key("a"),
                file: state("machine"),
                kept: state("reviewed"),
            },
            "the file says `a` is `machine`, but the record holds `reviewed`, which is \
             written to the file with the message",
        ),
        (
            Found::Foreign {
                key: key("a"),
                state: state("final"),
            },
            "the file says `a` is `final`, which the workflow has no state for, so it is \
             passed over",
        ),
    ];
    for (found, said) in found {
        assert_eq!(
            (found.key(), found.to_string()),
            (&key("a"), said.to_owned())
        );
    }
    let approved = recorded("approved", "Hello", None);
    let conflicts = [
        (
            Conflict::Twice {
                key: key("a"),
                kept: vec![reviewed.clone(), approved],
            },
            "`a` was moved on two branches, to `reviewed` and `approved`; choose where it stands",
        ),
        (
            Conflict::Disagree {
                key: key("a"),
                kept: reviewed,
                file: state("machine"),
            },
            "the file says `a` is `machine`, and the record `reviewed`; choose where it stands",
        ),
    ];
    for (conflict, said) in conflicts {
        assert_eq!(
            (conflict.key(), conflict.to_string()),
            (&key("a"), said.to_owned())
        );
    }
}

#[test]
fn a_file_that_does_not_say_where_a_translation_stands_is_told() {
    let config = config("");
    let xliff = xliff();
    // The source changed in the XLIFF file, and its target still says `final`.
    let approved = recorded("approved", "Hi", Some(ana()));
    let target = catalog("nl", &[("a", "Hoi", Some("approved")), ("b", "Doei", None)]);
    let reconciled = reconcile(
        &config,
        Authority::Both,
        Some(&xliff),
        &target,
        &kept(&[("a", &approved)]),
    );
    assert_eq!(reconciled.standings[&key("a")].state, state("outdated"));
    assert_eq!(
        reconciled.to_file,
        BTreeMap::from([(key("a"), state("outdated"))])
    );
    // Where the record wins, the file is told what it holds.
    let reviewed = recorded("reviewed", "Hello", Some(ana()));
    let target = catalog("nl", &[("a", "Hallo", Some("machine"))]);
    let reconciled = reconcile(
        &config,
        Authority::Sidecar,
        Some(&xliff),
        &target,
        &kept(&[("a", &reviewed)]),
    );
    assert_eq!(
        reconciled.to_file,
        BTreeMap::from([(key("a"), state("reviewed"))])
    );
}

#[test]
fn a_move_in_the_file_that_may_be_older_than_its_new_source_is_outdated() {
    let config = config("");
    let po = po();
    // On one branch someone approved it in the file, and on another its
    // source changed from `Hi` to `Hello`.
    let machine = recorded("machine", "Hi", None);
    let target = catalog("nl", &[("a", "Hoi", Some("approved"))]);
    let run = |kept: &Kept| reconcile(&config, Authority::File, Some(&po), &target, kept);
    let reconciled = run(&kept(&[("a", &machine)]));
    // Nobody Reef knows wrote it, and every move keeps that.
    let outdated = Standing {
        state: state("outdated"),
        fingerprint: Some(fingerprint("Hi")),
        by: Some(By::Reef),
        author: Some(By::Unknown),
        text: Some(written("Hoi")),
        at: Some(now()),
    };
    assert_eq!(reconciled.standings[&key("a")], outdated);
    let then = Found::Outdated {
        key: key("a"),
        was: state("approved"),
        now: state("outdated"),
    };
    let follows = |was: &str| Found::Followed {
        key: key("a"),
        was: state(was),
        now: state("approved"),
    };
    assert_eq!(reconciled.found, [follows("machine"), then]);
    assert_eq!(
        reconciled.to_file,
        BTreeMap::from([(key("a"), state("outdated"))])
    );
    // Moved on after the file said so, it translates the source there is.
    let reconciled = run(&kept(&[("a", &outdated)]));
    assert_eq!(
        reconciled.standings[&key("a")],
        Standing {
            author: Some(By::Unknown),
            ..fresh("approved", "Hello", "Hoi")
        }
    );
    assert_eq!(reconciled.found, [follows("outdated")]);
}

#[test]
fn a_translation_recorded_before_its_source_was_there_takes_it_when_it_comes() {
    let config = config("");
    let orphan = |state: &str| Standing {
        fingerprint: None,
        ..recorded(state, "", Some(ana()))
    };
    let target = catalog(
        "nl",
        &[
            ("a", "Hallo", None),
            ("b", "Doei", None),
            ("c", "Ja", None),
            ("z", "Oud", None),
        ],
    );
    let records = kept(&[
        ("a", &orphan("reviewed")),
        ("b", &orphan("outdated")),
        ("c", &orphan("missing")),
        ("z", &orphan("reviewed")),
    ]);
    let reconciled = reconcile(&config, Authority::Sidecar, None, &target, &records);
    // Who reviewed it, and when, stays. One that is outdated or missing is
    // no translation of the source there is.
    let known = recorded("reviewed", "Hello", Some(ana()));
    assert_eq!(
        reconciled.changes,
        [Change {
            key: key("a"),
            was: vec![orphan("reviewed")],
            now: Some(known.clone())
        }]
    );
    assert_eq!(reconciled.found, []);
    assert_eq!(reconciled.standings[&key("a")], known);
    assert_eq!(reconciled.standings[&key("z")], orphan("reviewed"));
}

#[test]
fn what_is_said_of_a_key_never_acts_on_the_terminal() {
    let hostile = key("a\u{1b}[2J\nok");
    let said = Found::Pruned {
        key: hostile.clone(),
        kept: Vec::new(),
    };
    assert!(
        said.to_string()
            .starts_with("`a\\u{1b}[2J\\nok` is no longer")
    );
    let conflict = Conflict::Disagree {
        key: hostile,
        kept: recorded("x\ry", "Hello", None),
        file: state("\u{202e}"),
    };
    assert_eq!(
        conflict.to_string(),
        "the file says `a\\u{1b}[2J\\nok` is `\\u{202e}`, and the record `x\\ry`; choose where \
         it stands"
    );
}

#[test]
fn a_text_changed_outside_reef_is_by_someone_not_known() {
    let config = config("");
    let reviewed = Standing {
        text: Some(written("Hallo")),
        ..recorded("reviewed", "Hello", Some(ana()))
    };
    let records = kept(&[("a", &reviewed)]);
    // The text Ana wrote is there: nothing changed.
    let same = catalog("nl", &[("a", "Hallo", None)]);
    let reconciled = reconcile(&config, Authority::Sidecar, None, &same, &records);
    assert_eq!(reconciled.standings[&key("a")], reviewed);
    assert_eq!(reconciled.found, []);
    // Someone changed it in the catalog: it stands where it stood, and who
    // wrote it is not known.
    let changed = catalog("nl", &[("a", "Hoi", None)]);
    let reconciled = reconcile(&config, Authority::Sidecar, None, &changed, &records);
    let rewritten = Standing {
        by: None,
        author: Some(By::Unknown),
        text: Some(written("Hoi")),
        at: Some(now()),
        ..reviewed.clone()
    };
    assert_eq!(reconciled.standings[&key("a")], rewritten);
    assert_eq!(reconciled.found, [Found::Rewritten { key: key("a") }]);
    assert_eq!(
        reconciled.found[0].to_string(),
        "the text of `a` changed outside Reef, so who wrote it is not known"
    );
    assert_eq!(
        reconciled.changes,
        [Change {
            key: key("a"),
            was: vec![reviewed.clone()],
            now: Some(rewritten),
        }]
    );
    // Moved and changed in the file, it keeps no writer either.
    let po = po();
    let moved = catalog("nl", &[("a", "Hoi", Some("machine"))]);
    let reconciled = reconcile(&config, Authority::File, Some(&po), &moved, &records);
    assert_eq!(
        reconciled.standings[&key("a")],
        Standing {
            state: state("machine"),
            author: Some(By::Unknown),
            ..fresh("machine", "Hello", "Hoi")
        }
    );
    // A record an older Reef wrote keeps no text, and tells no change.
    let older = kept(&[("a", &recorded("reviewed", "Hello", Some(ana())))]);
    let reconciled = reconcile(&config, Authority::Sidecar, None, &changed, &older);
    assert_eq!(reconciled.found, []);
    assert_eq!(reconciled.standings[&key("a")].by, Some(ana()));
}

#[test]
fn a_move_followed_from_a_file_whose_record_keeps_no_text_is_by_someone_not_known() {
    let strict = config("[workflow]\npreset = \"strict\"\n");
    // Ana's record, as an older Reef wrote it, keeps no text; the file moved
    // it, and its text changed too.
    let machine = recorded("machine", "Hello", Some(ana()));
    let target = catalog("nl", &[("a", "Hoi", Some("reviewed"))]);
    let reconciled = reconcile(
        &strict,
        Authority::File,
        None,
        &target,
        &kept(&[("a", &machine)]),
    );
    let followed = &reconciled.standings[&key("a")];
    assert_eq!(
        *followed,
        Standing {
            state: state("reviewed"),
            author: Some(By::Unknown),
            ..fresh("reviewed", "Hello", "Hoi")
        }
    );
    let flow = Flow::of(&strict, &locale("nl"));
    let bo = crate::person("bo", &[reef_model::Role::REVIEWER]);
    let twice = flow.advance(
        followed,
        &state("reviewed-twice"),
        &bo,
        &fingerprint("Hello"),
        at(2),
    );
    assert_eq!(twice, Err(reef_workflow::Refusal::Unattributed));
}

#[test]
fn a_text_in_a_state_read_as_missing_is_a_translation_all_the_same() {
    // xcstrings reads `new` as `missing`, and a file may hold a text in it.
    let target = catalog("nl", &[("a", "Hallo", Some("missing"))]);
    let (ana, bo) = (
        crate::person("ana", &[reef_model::Role::REVIEWER]),
        crate::person("bo", &[reef_model::Role::REVIEWER]),
    );
    let source = fingerprint("Hello");
    for (setting, after) in [
        ("", Err(reef_workflow::Refusal::Unattributed)),
        ("unknown_author = \"nobody\"\n", Ok(())),
    ] {
        let config = config(&format!("[workflow]\npreset = \"strict\"\n{setting}"));
        let reconciled = reconcile(&config, Authority::File, None, &target, &Kept::default());
        let found = &reconciled.standings[&key("a")];
        assert_eq!(found, &fresh("missing", "Hello", "Hallo"));
        assert!(found.translated());
        // Ana takes it on, which needs nobody else, and it keeps no writer.
        let flow = Flow::of(&config, &locale("nl"));
        let reviewed = flow
            .advance(found, &state("reviewed"), &ana, &source, at(2))
            .unwrap();
        assert_eq!(reviewed.author, Some(By::Unknown));
        let twice = flow.advance(&reviewed, &state("reviewed-twice"), &bo, &source, at(3));
        assert_eq!(twice.map(|_| ()), after, "{setting}");
    }
    // An empty text is no translation, in whatever state.
    let empty = catalog("nl", &[("a", "", Some("machine"))]);
    let reconciled = reconcile(&config(""), Authority::File, None, &empty, &Kept::default());
    assert_eq!(reconciled.standings[&key("a")].text, None);
}
