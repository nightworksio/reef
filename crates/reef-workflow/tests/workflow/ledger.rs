//! The ledger of `files` mode: a sidecar for each catalog in each locale.

use reef_model::{Catalog, Key};
use reef_workflow::{
    By, Change, Kept, Ledger, LedgerError, Sheet, Sidecar, SidecarError, Sidecars,
};

use crate::locale;
use crate::sidecar::{line, standing, written};
use crate::support::{Files, ready};

const PATH: &str = ".reef/state/nl/lang/nl/auth.php.jsonl";

fn sheet() -> Sheet {
    Sheet::of(&Catalog {
        path: "lang/nl/auth.php".to_owned(),
        locale: locale("nl"),
        namespace: Some("auth".to_owned()),
        entries: Vec::new(),
    })
}

fn change(
    key: &str,
    was: Option<&reef_workflow::Standing>,
    now: Option<&reef_workflow::Standing>,
) -> Change {
    Change {
        key: Key::new(key),
        was: was.cloned(),
        now: now.cloned(),
    }
}

#[test]
fn a_sheets_sidecar_is_under_its_locale_then_its_catalogs_path() {
    assert_eq!(sheet().sidecar(".reef/state"), PATH);
    assert_eq!(sheet().sidecar(".reef/state/"), PATH);
    let strings = Sheet {
        path: "ios/Localizable.xcstrings".to_owned(),
        locale: locale("pt-BR"),
    };
    assert_eq!(
        strings.sidecar("state"),
        "state/pt-BR/ios/Localizable.xcstrings.jsonl"
    );
}

#[test]
fn a_sheet_never_written_keeps_nothing() {
    let ledger = Sidecars::new(".reef/state", Files::default());
    assert_eq!(ready(ledger.read(&sheet())), Ok(Kept::default()));
}

#[test]
fn a_write_makes_the_sidecar_and_touches_only_its_changes() {
    let ledger = Sidecars::new(".reef/state", Files::default());
    let (a, b) = (standing("machine", None, 1), standing("reviewed", None, 2));
    let made = [change("b", None, Some(&b)), change("a", None, Some(&a))];
    assert_eq!(ready(ledger.write(&sheet(), &made)), Ok(()));
    let files = ledger.texts();
    assert_eq!(files.text(PATH), Some(written(&[("a", &a), ("b", &b)])));
    let kept = ready(ledger.read(&sheet())).unwrap();
    assert_eq!(kept.standings.len(), 2);

    // Nothing changes, and nothing is written.
    let again = [change("a", Some(&a), Some(&a))];
    assert_eq!(ready(ledger.write(&sheet(), &again)), Ok(()));
    assert_eq!(files.writes(), 1);

    // The last record goes, and the sidecar with it.
    let gone = [change("a", Some(&a), None), change("b", Some(&b), None)];
    assert_eq!(ready(ledger.write(&sheet(), &gone)), Ok(()));
    assert_eq!((files.text(PATH), files.writes()), (None, 2));
}

#[test]
fn a_change_that_did_not_see_the_latest_move_is_refused_whole() {
    let (a, b) = (standing("machine", None, 1), standing("reviewed", None, 2));
    let text = written(&[("a", &a), ("b", &b)]);
    let ledger = Sidecars::new(".reef/state", Files::with(PATH, &text));
    let approved = standing("approved", None, 3);
    let changes = [
        // Seen as it is.
        change("a", Some(&a), Some(&approved)),
        // Someone moved `b` since this was seen.
        change("b", Some(&a), Some(&approved)),
        // `c` was added since.
        change("c", Some(&a), None),
    ];
    assert_eq!(
        ready(ledger.write(&sheet(), &changes)),
        Err(LedgerError::Stale(vec![Key::new("b"), Key::new("c")]))
    );
    assert_eq!(ledger.texts().text(PATH), Some(text));
    assert_eq!(ledger.texts().writes(), 0);
}

#[test]
fn a_change_knows_what_the_one_before_it_made() {
    let (a, b) = (standing("machine", None, 1), standing("reviewed", None, 2));
    let mut kept = Kept::default();
    kept.standings.insert(Key::new("a"), a.clone());
    kept.twice.insert(Key::new("t"), vec![a.clone(), b.clone()]);
    let stale = |changes: &[Change]| -> Vec<String> {
        kept.stale(changes)
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    let none: Vec<String> = Vec::new();
    assert_eq!(
        stale(&[change("a", Some(&a), Some(&b)), change("a", Some(&b), None)]),
        none
    );
    assert_eq!(
        stale(&[change("a", Some(&a), Some(&b)), change("a", Some(&a), None)]),
        ["a"]
    );
    // Whoever saw either side of a conflict may settle it.
    assert_eq!(stale(&[change("t", Some(&b), Some(&a))]), none);
    assert_eq!(stale(&[change("t", None, Some(&a))]), ["t"]);
    let c = standing("approved", None, 3);
    assert_eq!(stale(&[change("t", Some(&c), Some(&a))]), ["t"]);
    // A key is named once.
    assert_eq!(
        stale(&[change("x", Some(&a), None), change("x", Some(&a), None)]),
        ["x"]
    );
}

#[test]
fn a_sidecar_reef_cannot_read_is_named_with_its_line() {
    let ledger = Sidecars::new(".reef/state", Files::with(PATH, "{\n"));
    let unreadable = LedgerError::Unreadable {
        path: PATH.to_owned(),
        error: SidecarError {
            line: 1,
            what: "this is not a record: EOF while parsing an object".to_owned(),
            fix: "write the record as Reef does, or remove the line and run Reef again".to_owned(),
        },
    };
    assert_eq!(ready(ledger.read(&sheet())), Err(unreadable.clone()));
    assert_eq!(ready(ledger.write(&sheet(), &[])), Err(unreadable.clone()));
    assert_eq!(
        unreadable.to_string(),
        format!(
            "{PATH}: line 1: this is not a record: EOF while parsing an object; write the \
             record as Reef does, or remove the line and run Reef again"
        )
    );
}

#[test]
fn files_out_of_reach_are_said_so() {
    let broken = Sidecars::new(
        ".reef/state",
        Files {
            broken: true,
            ..Files::default()
        },
    );
    let out = LedgerError::Port(format!("{PATH} is out of reach"));
    assert_eq!(ready(broken.read(&sheet())), Err(out.clone()));
    assert_eq!(ready(broken.write(&sheet(), &[])), Err(out.clone()));
    assert_eq!(
        out.to_string(),
        format!("the record of the states cannot be reached: {PATH} is out of reach")
    );
    let read_only = Sidecars::new(
        ".reef/state",
        Files {
            read_only: true,
            ..Files::default()
        },
    );
    let a = standing("machine", Some(By::Reef), 1);
    assert_eq!(
        ready(read_only.write(&sheet(), &[change("a", None, Some(&a))])),
        Err(LedgerError::Port(format!("{PATH} is read-only")))
    );
}

#[test]
fn a_stale_write_says_which_keys_moved() {
    let stale: LedgerError<String> = LedgerError::Stale(vec![Key::new("a"), Key::new("b")]);
    assert_eq!(
        stale.to_string(),
        "`a`, `b` moved since; nothing was written, so look at where they stand now"
    );
    let error: &dyn std::error::Error = &stale;
    assert!(error.source().is_none());
}

#[test]
fn a_sidecar_read_through_the_ledger_is_the_sidecar_read_alone() {
    let a = standing("machine", None, 1);
    let text = format!("{}\n", line("a", &a));
    let ledger = Sidecars::new(".reef/state", Files::with(PATH, &text));
    assert_eq!(
        ready(ledger.read(&sheet())),
        Ok(Sidecar::parse(&text).unwrap().kept())
    );
}
