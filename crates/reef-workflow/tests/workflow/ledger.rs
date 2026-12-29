//! The ledger of `files` mode: a sidecar for each catalog in each locale.

use lunarlight_files::{Below, Error, Files as _, FilesError, FilesErrorKind, Kept as Written};
use lunarlight_testkit::{FakeFiles, answered};
use reef_model::{Catalog, Key};
use reef_workflow::{
    By, Change, Kept, Ledger, LedgerError, Sheet, Sidecar, SidecarError, Sidecars, Standing,
};

use crate::locale;
use crate::sidecar::{line, standing, written};

const PATH: &str = ".reef/state/nl/lang/nl/auth.php.jsonl";

fn sheet() -> Sheet {
    Sheet::of(&Catalog {
        path: "lang/nl/auth.php".to_owned(),
        locale: locale("nl"),
        namespace: Some("auth".to_owned()),
        entries: Vec::new(),
    })
}

fn path() -> Below {
    Below::new(PATH).unwrap()
}

/// Files in memory that hold `text` as the sheet's sidecar.
fn files(text: &[u8]) -> FakeFiles {
    let files = FakeFiles::new();
    answered(files.write(&path(), text.to_vec(), Written::SHARED))
        .unwrap()
        .unwrap();
    files
}

/// The sheet's sidecar, where there is one.
fn text(files: &FakeFiles) -> Option<String> {
    let bytes = answered(files.read(&path(), u64::MAX)).unwrap().unwrap();
    bytes.map(|bytes| String::from_utf8(bytes).unwrap())
}

fn read(ledger: &Sidecars<FakeFiles>) -> Result<Kept, LedgerError<FilesError>> {
    answered(ledger.read(&sheet())).unwrap()
}

fn write(ledger: &Sidecars<FakeFiles>, changes: &[Change]) -> Result<(), LedgerError<FilesError>> {
    answered(ledger.write(&sheet(), changes)).unwrap()
}

fn change(key: &str, was: Option<&Standing>, now: Option<&Standing>) -> Change {
    Change {
        key: Key::new(key),
        was: was.into_iter().cloned().collect(),
        now: now.cloned(),
    }
}

#[test]
fn a_sheets_sidecar_is_under_its_locale_then_its_catalogs_path() {
    assert_eq!(sheet().sidecar(".reef/state"), Ok(path()));
    assert_eq!(sheet().sidecar("./.reef/state/"), Ok(path()));
    let strings = Sheet {
        path: "ios/Localizable.xcstrings".to_owned(),
        locale: locale("pt-BR"),
    };
    assert_eq!(
        strings.sidecar("state").unwrap().as_str(),
        "state/pt-BR/ios/Localizable.xcstrings.jsonl"
    );
}

#[test]
fn a_sheet_never_written_keeps_nothing() {
    let ledger = Sidecars::new(".reef/state", FakeFiles::new());
    assert_eq!(read(&ledger), Ok(Kept::default()));
}

#[test]
fn a_write_makes_the_sidecar_and_touches_only_its_changes() {
    let ledger = Sidecars::new(".reef/state", FakeFiles::new());
    let (a, b) = (standing("machine", None, 1), standing("reviewed", None, 2));
    let made = [change("b", None, Some(&b)), change("a", None, Some(&a))];
    assert_eq!(write(&ledger, &made), Ok(()));
    let files = ledger.files();
    assert_eq!(text(files), Some(written(&[("a", &a), ("b", &b)])));
    assert_eq!(files.kept(&path()), Some(Written::SHARED));
    let kept = read(&ledger).unwrap();
    assert_eq!(kept.standings.len(), 2);

    // Nothing changes, and nothing is written.
    let again = [change("a", Some(&a), Some(&a))];
    assert_eq!(write(&ledger, &again), Ok(()));
    assert_eq!(files.writes(&path()), 1);

    // The last record goes, and the sidecar with it.
    let gone = [change("a", Some(&a), None), change("b", Some(&b), None)];
    assert_eq!(write(&ledger, &gone), Ok(()));
    assert_eq!((text(files), files.writes(&path())), (None, 1));
}

#[test]
fn a_change_that_did_not_see_the_latest_move_is_refused_whole() {
    let (a, b) = (standing("machine", None, 1), standing("reviewed", None, 2));
    let before = written(&[("a", &a), ("b", &b)]);
    let ledger = Sidecars::new(".reef/state", files(before.as_bytes()));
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
        write(&ledger, &changes),
        Err(LedgerError::Stale(vec![Key::new("b"), Key::new("c")]))
    );
    assert_eq!(text(ledger.files()), Some(before));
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
    // Only whoever saw both sides of a conflict may settle it: one who saw
    // `t` before git merged the other side in does not know of it.
    let saw = |was: &[&Standing]| Change {
        was: was.iter().copied().cloned().collect(),
        ..change("t", None, Some(&a))
    };
    assert_eq!(stale(&[saw(&[&a, &b])]), none);
    for was in [&[][..], &[&a], &[&b], &[&b, &a]] {
        assert_eq!(stale(&[saw(was)]), ["t"], "{was:?}");
    }
    // A key is named once.
    assert_eq!(
        stale(&[change("x", Some(&a), None), change("x", Some(&a), None)]),
        ["x"]
    );
}

#[test]
fn a_sidecar_reef_cannot_read_is_named_with_its_line() {
    let ledger = Sidecars::new(".reef/state", files(b"{\n"));
    let unreadable = LedgerError::Unreadable {
        path: PATH.to_owned(),
        error: SidecarError {
            line: 1,
            what: "this is not a record: EOF while parsing an object".to_owned(),
            fix: "write the record as Reef does, or remove the line and run Reef again".to_owned(),
        },
    };
    assert_eq!(read(&ledger), Err(unreadable.clone()));
    let a = standing("machine", None, 1);
    let add = [change("a", None, Some(&a))];
    assert_eq!(write(&ledger, &add), Err(unreadable.clone()));
    // What could not be read is left as it was.
    assert_eq!(text(ledger.files()), Some("{\n".to_owned()));
    assert_eq!(
        unreadable.to_string(),
        format!(
            "{PATH}: line 1: this is not a record: EOF while parsing an object; write the \
             record as Reef does, or remove the line and run Reef again"
        )
    );
}

#[test]
fn a_sidecar_that_is_not_text_is_named_with_its_line() {
    let mut bytes = format!("{}\n\n", line("a", &standing("machine", None, 1))).into_bytes();
    bytes.extend([b'{', 0xff]);
    let ledger = Sidecars::new(".reef/state", files(&bytes));
    let error = read(&ledger).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "{PATH}: line 3: this is not UTF-8; save the file as UTF-8, or take it back from git"
        )
    );
    assert_eq!(write(&ledger, &[]), Err(error));
}

#[test]
fn a_sheet_outside_the_project_has_no_sidecar() {
    for (path, dir, error) in [
        ("../../../nl.json", ".reef/state", "parent"),
        ("nl.json", "../state", "parent"),
        ("nl.json", "/var/state", "absolute"),
        ("lang\\..\\nl.json", ".reef/state", "backslash"),
        ("nl\0.json", ".reef/state", "nul"),
    ] {
        let sheet = Sheet {
            path: path.to_owned(),
            locale: locale("nl"),
        };
        assert_eq!(sheet.sidecar(dir).map_err(Error::kind), Err(error));
        let ledger = Sidecars::new(dir, FakeFiles::new());
        let a = standing("machine", None, 1);
        let changes = [change("a", None, Some(&a))];
        let refused = answered(ledger.write(&sheet, &changes)).unwrap();
        assert!(matches!(&refused, Err(LedgerError::Outside { path: said, .. }) if said == path));
        assert_eq!(
            answered(ledger.read(&sheet)).unwrap().unwrap_err(),
            refused.unwrap_err()
        );
        assert_eq!(ledger.files().paths(), Vec::<String>::new());
    }
    let outside: LedgerError<FilesError> = LedgerError::Outside {
        path: "../nl\n.json".to_owned(),
        error: Error::Empty,
    };
    assert_eq!(
        outside.to_string(),
        "../nl\\n.json: the record of its states has no place in the project: the path names its \
         directory itself, not a file below it"
    );
}

#[test]
fn files_out_of_reach_are_said_so() {
    let refused = FilesError::new(FilesErrorKind::Refused, &path(), "Permission denied");
    let out = LedgerError::Port(refused.clone());
    let a = standing("machine", Some(By::Reef), 1);
    let ledger = Sidecars::new(".reef/state", files(b""));
    ledger.files().fail_next(refused.clone());
    assert_eq!(read(&ledger), Err(out.clone()));
    ledger.files().fail_next(refused);
    assert_eq!(
        write(&ledger, &[change("a", None, Some(&a))]),
        Err(out.clone())
    );
    assert_eq!(
        out.to_string(),
        format!(
            "the record of the states cannot be reached: {PATH}: the platform refused: \
             Permission denied"
        )
    );
    // A directory stands where the sidecar would go.
    let below = Below::new(&format!("{PATH}/x")).unwrap();
    let taken = FakeFiles::new();
    answered(taken.write(&below, Vec::new(), Written::SHARED))
        .unwrap()
        .unwrap();
    let ledger = Sidecars::new(".reef/state", taken);
    let failed = write(&ledger, &[change("a", None, Some(&a))]);
    assert!(matches!(failed, Err(LedgerError::Port(_))), "{failed:?}");
}

#[test]
fn a_stale_write_says_which_keys_moved() {
    let stale: LedgerError<FilesError> = LedgerError::Stale(vec![Key::new("a"), Key::new("b\r")]);
    assert_eq!(
        stale.to_string(),
        "`a`, `b\\r` moved since; nothing was written, so look at where they stand now"
    );
    let error: &dyn std::error::Error = &stale;
    assert!(error.source().is_none());
}

#[test]
fn a_sidecar_read_through_the_ledger_is_the_sidecar_read_alone() {
    let a = standing("machine", None, 1);
    let text = format!("{}\n", line("a", &a));
    let ledger = Sidecars::new(".reef/state", files(text.as_bytes()));
    assert_eq!(read(&ledger), Ok(Sidecar::parse(&text).unwrap().kept()));
}

#[test]
fn a_text_copied_from_its_source_is_told_from_a_translation() {
    let source = crate::fingerprint("Save");
    let copied = Standing::copied(source.clone());
    assert_eq!(copied.fingerprint, Some(source));
    assert_eq!(copied.by, Some(By::Reef));
    assert!(copied.is_copy());
    assert!(!Standing::missing().is_copy());
    let by_nobody = Standing { by: None, ..copied };
    assert!(!by_nobody.is_copy());
}
