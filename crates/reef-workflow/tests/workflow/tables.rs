//! The state tables a test holds reconciling and the doctor to: those the PO
//! and XLIFF formats give, as `reef-formats` writes them.

use std::collections::BTreeMap;

use reef_model::State;
use reef_workflow::StateTable;

/// A format's states, read and written.
#[derive(Debug, Clone, Default)]
pub(crate) struct Table {
    reads: Vec<(String, State)>,
    writes: BTreeMap<State, Vec<String>>,
}

impl Table {
    pub(crate) fn of(reads: &[(&str, &str)], writes: &[(&str, &[&str])]) -> Self {
        Self {
            reads: reads
                .iter()
                .map(|(native, state)| ((*native).to_owned(), State::new(*state)))
                .collect(),
            writes: writes
                .iter()
                .map(|(state, natives)| {
                    let natives = natives.iter().map(|native| (*native).to_owned());
                    (State::new(*state), natives.collect())
                })
                .collect(),
        }
    }
}

impl StateTable for Table {
    fn reads(&self) -> Vec<(&str, &State)> {
        self.reads
            .iter()
            .map(|(native, state)| (native.as_str(), state))
            .collect()
    }

    fn writes(&self, state: &State) -> &[String] {
        self.writes.get(state).map_or(&[], Vec::as_slice)
    }
}

/// PO's: a message is fuzzy, or it is not.
pub(crate) fn po() -> Table {
    Table::of(
        &[("fuzzy", "machine"), ("translated", "approved")],
        &[
            ("missing", &["fuzzy"]),
            ("outdated", &["fuzzy"]),
            ("machine", &["fuzzy"]),
            ("reviewed", &["translated"]),
            ("reviewed-twice", &["translated"]),
            ("approved", &["translated"]),
            ("done", &["translated"]),
        ],
    )
}

/// XLIFF's, 1.2's and 2's.
pub(crate) fn xliff() -> Table {
    Table::of(
        &[
            ("new", "missing"),
            ("needs-translation", "missing"),
            ("needs-adaptation", "missing"),
            ("needs-l10n", "missing"),
            ("initial", "missing"),
            ("needs-review-translation", "machine"),
            ("needs-review-adaptation", "machine"),
            ("needs-review-l10n", "machine"),
            ("translated", "machine"),
            ("signed-off", "reviewed"),
            ("reviewed", "reviewed"),
            ("final", "approved"),
        ],
        &[
            ("missing", &["needs-translation", "initial"]),
            ("outdated", &["needs-review-translation", "initial"]),
            ("machine", &["translated"]),
            ("reviewed", &["signed-off", "reviewed"]),
            ("reviewed-twice", &["signed-off", "reviewed"]),
            ("approved", &["final"]),
            ("done", &["final"]),
        ],
    )
}

#[test]
fn a_state_is_read_back_as_the_format_says_it() {
    let (po, xliff) = (po(), xliff());
    let back = |table: &Table, state: &str| -> Vec<String> {
        let back = table.round_trip(&State::new(state));
        back.iter().map(ToString::to_string).collect()
    };
    assert_eq!(back(&po, "reviewed"), ["approved"]);
    assert_eq!(back(&po, "machine"), ["machine"]);
    assert_eq!(back(&po, "legal"), Vec::<String>::new());
    assert_eq!(back(&xliff, "outdated"), ["machine", "missing"]);
    assert_eq!(back(&xliff, "reviewed"), ["reviewed"]);
    assert_eq!(po.read("fuzzy"), Some(&State::new("machine")));
    assert_eq!(po.read("obsolete"), None);
}

#[test]
fn a_file_agrees_with_a_record_it_cannot_tell_from_its_own_state() {
    let po = po();
    let agrees = |kept: &str, file: &str| po.agrees(&State::new(kept), &State::new(file));
    assert!(agrees("approved", "approved"));
    assert!(agrees("reviewed", "approved"));
    assert!(agrees("outdated", "machine"));
    // A state PO cannot say leaves the file's state as it was.
    assert!(agrees("legal", "machine"));
    assert!(!agrees("reviewed", "machine"));
    assert!(!agrees("machine", "approved"));
}
