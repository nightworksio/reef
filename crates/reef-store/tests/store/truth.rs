//! What each truth mode reads and writes.

use lunarlight_files::{Below, Files as _, FilesError, FilesErrorKind, Kept as Written};
use lunarlight_store::{RecordError, StoreError};
use lunarlight_testkit::{FakeFiles, FakeKv, answered};
use reef_config::Truth;
use reef_model::Key;
use reef_store::{Mode, Space, StoreLedger, Truthful, Unreached, Waits};
use reef_workflow::{Ledger, LedgerError, Sheet, Sidecars};

use crate::{change, locale, sheet, standing};

type Either = Truthful<FakeFiles, FakeKv>;

#[test]
fn files_and_store_are_served_and_hybrid_waits_for_the_merge() {
    assert_eq!(Mode::of(Truth::Files), Ok(Mode::Files));
    assert_eq!(Mode::of(Truth::Store), Ok(Mode::Store));
    let waits = Mode::of(Truth::Hybrid).unwrap_err();
    assert_eq!(
        waits.to_string(),
        "`hybrid` truth waits for lunarlight-merge, the three-way merge its sync is made of"
    );
    let error: &dyn std::error::Error = &waits;
    assert!(error.source().is_none());
    assert_eq!(
        waits,
        Waits {
            what: "`hybrid` truth",
            on: "lunarlight-merge, the three-way merge its sync is made of",
        }
    );
}

#[test]
fn either_ledger_says_what_it_could_not_reach() {
    let a = standing("machine", 1);
    let add = [change("a", &[], Some(&a))];
    let at = sheet("lang/nl.json");

    let refused = FilesError::new(
        FilesErrorKind::Refused,
        &Below::new("x").unwrap(),
        "Permission denied",
    );
    let files = FakeFiles::new();
    files.fail_next(refused.clone());
    let either: Either = Truthful::Files(Sidecars::new(".reef/state", files));
    let out = answered(either.write(&at, &add)).unwrap().unwrap_err();
    assert_eq!(out, LedgerError::Port(Unreached::Files(refused.clone())));
    assert_eq!(
        out.to_string(),
        format!("the record of the states cannot be reached: {refused}")
    );

    let away = StoreError::unavailable("no answer");
    let kv = FakeKv::default();
    kv.fail_next(away.clone());
    let either: Either = Truthful::Store(StoreLedger::new(kv, Space::new("app")));
    let out = answered(either.read(&at)).unwrap().unwrap_err();
    let unreached = Unreached::Store(RecordError::Store(away));
    assert_eq!(out, LedgerError::Port(unreached.clone()));
    assert_eq!(
        unreached.to_string(),
        "the store could not be reached: no answer"
    );
    let error: &dyn std::error::Error = &unreached;
    assert!(error.source().is_none());

    // What is refused for itself is said as the ledger beneath says it.
    let either: Either = Truthful::Files(Sidecars::new(".reef/state", FakeFiles::new()));
    let outside = Sheet {
        path: "../nl.json".to_owned(),
        locale: locale("nl"),
    };
    let out = answered(either.read(&outside)).unwrap();
    assert!(matches!(out, Err(LedgerError::Outside { .. })), "{out:?}");
    let path = Below::new(".reef/state/nl/lang/nl.json.jsonl").unwrap();
    let files = FakeFiles::new();
    answered(files.write(&path, b"{".to_vec(), Written::SHARED))
        .unwrap()
        .unwrap();
    let either: Either = Truthful::Files(Sidecars::new(".reef/state", files));
    let out = answered(either.read(&at)).unwrap();
    assert!(
        matches!(out, Err(LedgerError::Unreadable { .. })),
        "{out:?}"
    );
    let either: Either = Truthful::Store(StoreLedger::new(FakeKv::default(), Space::new("app")));
    answered(either.write(&at, &add)).unwrap().unwrap();
    let stale = answered(either.write(&at, &add)).unwrap();
    assert_eq!(stale, Err(LedgerError::Stale(vec![Key::new("a")])));
}
