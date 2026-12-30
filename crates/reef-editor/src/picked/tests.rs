use super::*;
use crate::api::Found;

fn listed(key: &str, version: &str) -> Listed {
    Listed {
        path: "lang/nl.json".to_owned(),
        key: key.to_owned(),
        source: key.to_owned(),
        translation: None,
        state: "reviewed".to_owned(),
        version: version.to_owned(),
    }
}

fn seen(picked: &Picked) -> Vec<(String, String)> {
    let messages = picked.messages().into_iter();
    messages.map(|one| (one.key, one.seen)).collect()
}

fn named(of: &[(&str, &str)]) -> Vec<(String, String)> {
    let of = of.iter();
    of.map(|(key, seen)| ((*key).to_owned(), (*seen).to_owned()))
        .collect()
}

fn each(key: &str, outcome: Outcome) -> Each {
    Each {
        path: "lang/nl.json".to_owned(),
        key: key.to_owned(),
        outcome,
    }
}

fn found(severity: &str, what: &str) -> Found {
    Found {
        severity: severity.to_owned(),
        when: String::new(),
        what: what.to_owned(),
    }
}

#[test]
fn a_message_is_selected_at_the_version_it_was_listed_at() {
    let mut picked = Picked::default();
    picked.turn(&listed("a", "1"));
    picked.turn(&listed("b", "1"));
    // Listed anew since, it is still what was seen.
    picked.add(&listed("a", "2"));
    assert_eq!(seen(&picked), named(&[("a", "1"), ("b", "1")]));
    assert!(picked.has(&listed("a", "2")) && !picked.has(&listed("c", "1")));
    assert_eq!(picked.unseen(&[listed("b", "1"), listed("c", "1")]), 1);
    assert_eq!(picked.unseen(&[]), 2);
    picked.turn(&listed("a", "2"));
    assert_eq!(seen(&picked), named(&[("b", "1")]));
    assert_eq!(picked.count(), 1);
}

#[test]
fn only_what_an_engine_may_take_the_place_of_is_asked_for_again() {
    let mut picked = Picked::default();
    for key in ["a", "b", "c"] {
        picked.turn(&listed(key, "1"));
    }
    let standing = |key: &str, state: &str| Listed {
        state: state.to_owned(),
        ..listed(key, "2")
    };
    // `c` is listed no more, and `d` is not selected.
    let queue = Queue {
        messages: vec![
            standing("a", "machine"),
            standing("b", "approved"),
            standing("d", "machine"),
        ],
        ..Queue::default()
    };
    let states = ["missing", "machine"].map(str::to_owned);
    let again = picked.again(&queue, &states);
    let spots: Vec<&str> = again.messages.iter().map(|one| one.key.as_str()).collect();
    assert_eq!((spots, again.kept), (vec!["a"], 2));
    assert_eq!(picked.again(&queue, &[]).messages, []);
    picked.asked(&again.messages);
    assert_eq!(seen(&picked), named(&[("b", "1"), ("c", "1")]));
}

#[test]
fn what_was_refused_stays_selected_with_why_and_as_it_is_now() {
    let mut picked = Picked::default();
    for key in ["done", "failed", "gone", "stale", "untried"] {
        picked.add(&listed(key, "1"));
    }
    let written = Outcome::Written {
        state: "approved".to_owned(),
        warnings: Vec::new(),
    };
    let failed = Outcome::Failed {
        problems: vec![
            found("error", "`:date` is missing"),
            found("warn", "long"),
            found("error", "`:n` is missing"),
        ],
    };
    let refused = || Outcome::Refused {
        why: "stale".to_owned(),
        what: "it changed".to_owned(),
        todo: "read it again".to_owned(),
    };
    let sum = picked.came(&Done {
        outcomes: vec![
            each("done", written),
            each("failed", failed),
            each("gone", refused()),
            each("stale", refused()),
            // One that was let go of in the meantime.
            each("other", refused()),
        ],
    });
    assert_eq!(sum, Sum { done: 1, left: 4 });
    assert!(!picked.has(&listed("done", "1")));
    let why = |key: &str| picked.why(&listed(key, "1")).map(str::to_owned);
    assert_eq!(
        why("failed").as_deref(),
        Some("The checks: `:date` is missing, `:n` is missing.")
    );
    assert_eq!(
        why("stale").as_deref(),
        Some("Refused: it changed; read it again.")
    );
    assert_eq!((why("untried"), why("other")), (None, None));

    let messages = ["failed", "stale", "untried"].map(|key| listed(key, "2"));
    picked.read(&Queue {
        messages: messages.to_vec(),
        ..Queue::default()
    });
    // What was not tried is still what was seen, and an approval of it is
    // refused where it changed.
    assert_eq!(
        seen(&picked),
        named(&[("failed", "2"), ("stale", "2"), ("untried", "1")])
    );
}
