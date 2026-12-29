//! The state tables a test holds reconciling and the doctor to: those the PO
//! and XLIFF formats give.

use reef_model::{FormatId, State, StateMap};
use reef_workflow::StateTable;

/// What `format` maps its states to, unless a catalog says otherwise.
fn states(format: FormatId) -> StateMap {
    reef_formats::format(format)
        .and_then(reef_formats::Format::states)
        .expect("the format keeps states")
}

/// PO's: a message is fuzzy, or it is not.
pub(crate) fn po() -> StateMap {
    states(FormatId::Po)
}

/// XLIFF's, 1.2's and 2's.
pub(crate) fn xliff() -> StateMap {
    states(FormatId::Xliff)
}

#[test]
fn a_state_is_read_back_as_the_format_says_it() {
    let (po, xliff) = (po(), xliff());
    let back = |table: &StateMap, state: &str| -> Vec<String> {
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

#[test]
fn a_silent_file_says_only_what_its_format_cannot() {
    let po = po();
    let says = |kept: &str, file: Option<&str>| {
        let file = file.map(State::new);
        po.says(&State::new(kept), file.as_ref())
    };
    assert!(says("legal", None));
    assert!(!says("machine", None));
    assert!(says("reviewed", Some("approved")));
    assert!(!says("machine", Some("approved")));
}
