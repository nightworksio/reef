//! A project's files put into the store of `store` truth.

use lunarlight_store::StoreError;
use lunarlight_testkit::{FakeClock, answered};
use reef_model::{Fingerprint, Key};
use reef_store::{Imported, ImportedSheet, Kind, import};
use reef_workflow::{Sheet, Standing};

use crate::rig::{Rig, dutch, english, entry, of, space};
use crate::{held, standing};

const EN: &str = "{\n    \"a\": \"A\",\n    \"b\": \"B\",\n    \"c\": \"C\"\n}\n";
const NL: &str = "{\n    \"a\": \"Aap\",\n    \"b\": \"Beer\"\n}\n";

fn run(rig: &Rig) -> Imported {
    let from = (&rig.files, &rig.kv, &space());
    let paths = rig.files.paths();
    answered(import(&rig.config, from, &paths, &FakeClock::default())).unwrap()
}

/// What came of `sheet`: what went into the store, out of it, and was left.
fn came(sheet: &Sheet, [written, removed, left]: [&[&str]; 3]) -> ImportedSheet {
    let keys = |keys: &[&str]| keys.iter().map(|key| Key::new(*key)).collect();
    ImportedSheet {
        sheet: sheet.clone(),
        written: keys(written),
        removed: keys(removed),
        left: keys(left),
        undecided: Vec::new(),
    }
}

#[test]
fn a_project_s_first_messages_come_with_where_they_stand() {
    let rig = Rig::json(EN, NL);
    let (en, nl) = (english("lang/en.json"), dutch("lang/nl.json"));
    let approved = of("Aap", standing("approved", 1));
    rig.move_file(&nl, "a", Some(&approved));
    let files = rig.text("lang/nl.json");
    let imported = run(&rig);
    let expected = Imported {
        sheets: vec![
            came(&en, [&["a", "b", "c"], &[], &[]]),
            came(&nl, [&["a", "b"], &[], &[]]),
        ],
        failed: Vec::new(),
    };
    assert_eq!(imported, expected);
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Aap"));
    assert_eq!(rig.stand(&nl, "a")[0], Some(approved));
    // Nothing says where it stands, and nothing is said.
    assert_eq!(rig.stored(&nl, "b").as_deref(), Some("Beer"));
    assert_eq!(rig.stand(&nl, "b")[0], None);
    assert_eq!(rig.text("lang/nl.json"), files);
    // Once more, nothing comes of it.
    let before = rig.all();
    let nothing = vec![came(&en, [&[]; 3]), came(&nl, [&[]; 3])];
    assert_eq!(run(&rig).sheets, nothing);
    assert_eq!(rig.all(), before);
}

#[test]
fn the_source_is_the_code_s_and_a_translation_the_store_s() {
    let rig = Rig::json(EN, NL);
    let (en, nl) = (english("lang/en.json"), dutch("lang/nl.json"));
    run(&rig);
    // Written in the store since, and beside it in the files.
    let written = of("Hond", standing("approved", 3));
    rig.store(&nl, "a", Some(held("Hond")));
    rig.move_store(&nl, "a", Some(&written));
    rig.write(
        "lang/en.json",
        "{\n    \"a\": \"An A\",\n    \"d\": \"D\"\n}\n",
    );
    rig.write(
        "lang/nl.json",
        "{\n    \"a\": \"Kat\",\n    \"d\": \"Das\"\n}\n",
    );
    rig.move_file(&nl, "a", Some(&of("Kat", standing("machine", 4))));
    let imported = run(&rig);
    assert_eq!(
        imported.sheets,
        [
            came(&en, [&["a", "d"], &["b", "c"], &[]]),
            came(&nl, [&["d"], &[], &["a"]]),
        ]
    );
    assert_eq!(rig.stored(&en, "a").as_deref(), Some("An A"));
    assert_eq!(rig.stored(&en, "b"), None);
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Hond"));
    assert_eq!(rig.stand(&nl, "a")[0], Some(written));
    // A file that is empty takes nothing out of the store.
    rig.write("lang/en.json", "{}\n");
    let imported = run(&rig);
    assert_eq!(imported.sheets[0], came(&en, [&[]; 3]));
    assert_eq!(rig.stored(&en, "a").as_deref(), Some("An A"));
}

#[test]
fn an_import_that_was_stopped_is_finished_by_the_next() {
    let whole = {
        let rig = Rig::json(EN, NL);
        rig.move_file(
            &dutch("lang/nl.json"),
            "a",
            Some(&of("Aap", standing("approved", 1))),
        );
        run(&rig);
        rig.all()
    };
    // The source, the translations and their record are a write each.
    for stopped in 0..3 {
        let rig = Rig::json(EN, NL);
        let nl = dutch("lang/nl.json");
        rig.move_file(&nl, "a", Some(&of("Aap", standing("approved", 1))));
        rig.stop_after(stopped);
        let imported = run(&rig);
        let [(sheet, why)] = imported.failed.as_slice() else {
            panic!("{imported:?}");
        };
        let at = if stopped == 0 {
            "lang/en.json"
        } else {
            "lang/nl.json"
        };
        assert_eq!(sheet.path, at, "{stopped}");
        assert!(why.contains("it was stopped"), "{why}");
        // It goes no further once the store is away.
        assert_eq!(imported.sheets.len(), usize::from(stopped > 0));
        rig.stop_after(usize::MAX);
        let written = run(&rig).sheets.remove(1).written;
        assert!(written.contains(&Key::new("a")), "{written:?}");
        assert_eq!(rig.all(), whole, "{stopped}");
    }
}

#[test]
fn a_record_is_taken_of_the_text_that_is_there_and_over_none_of_the_store_s() {
    let rig = Rig::json(EN, NL);
    let nl = dutch("lang/nl.json");
    // Changed in git since it was approved.
    rig.move_file(&nl, "a", Some(&of("Kat", standing("approved", 1))));
    // Known to the store already.
    let known = of("Beer", standing("reviewed", 2));
    rig.store(&nl, "b", Some(held("Beer")));
    rig.move_store(&nl, "b", Some(&known));
    rig.move_file(&nl, "b", Some(&of("Beer", standing("machine", 1))));
    let imported = run(&rig);
    assert_eq!(imported.sheets[1], came(&nl, [&["a"], &[], &[]]));
    assert_eq!(rig.stand(&nl, "a")[0], None);
    assert_eq!(rig.stand(&nl, "b")[0], Some(known));
}

#[test]
fn a_text_that_only_copies_its_source_and_a_key_in_conflict_are_not_imported() {
    let rig = Rig::json(EN, "{\n    \"a\": \"A\",\n    \"b\": \"Beer\"\n}\n");
    let nl = dutch("lang/nl.json");
    rig.move_file(
        &nl,
        "a",
        Some(&Standing::copied(Fingerprint::of(&entry("a", "A")))),
    );
    let twice = "\n{\"key\":\"b\",\"state\":\"machine\"}\n{\"key\":\"b\",\"state\":\"approved\"}\n";
    let sidecar = ".reef/state/nl/lang/nl.json.jsonl";
    let kept = rig.text(sidecar).unwrap() + twice;
    rig.write(sidecar, &kept);
    let imported = run(&rig);
    let expected = ImportedSheet {
        undecided: vec![
            "`b` was moved on two branches, to `machine` and `approved`; choose where it stands"
                .to_owned(),
        ],
        ..came(&nl, [&[]; 3])
    };
    assert_eq!(imported.sheets[1], expected);
    assert_eq!((rig.stored(&nl, "a"), rig.stored(&nl, "b")), (None, None));
}

#[test]
fn a_file_that_says_states_is_believed_of_what_it_says() {
    let po = |flags: &str, text: &str| format!("{flags}msgid \"Hello\"\nmsgstr \"{text}\"\n");
    let rig = Rig::new(
        "po",
        "po/{locale}.po",
        &[
            ("po/en.po", &po("", "Hello")),
            ("po/nl.po", &po("#, fuzzy\n", "Hallo")),
        ],
    );
    run(&rig);
    let stands = rig.stand(&dutch("po/nl.po"), "Hello")[0].clone().unwrap();
    assert_eq!(stands.state.as_str(), "machine");
    assert_eq!(stands.by, None);
    let source = Fingerprint::of(&entry("Hello", "Hello"));
    assert_eq!(stands.fingerprint, Some(source));
}

#[test]
fn a_sheet_that_does_not_read_is_said_and_the_others_go_on() {
    let rig = Rig::json("{", NL);
    let imported = run(&rig);
    let [(sheet, why)] = imported.failed.as_slice() else {
        panic!("{imported:?}");
    };
    assert_eq!(sheet, &english("lang/en.json"));
    assert!(why.starts_with("it cannot be read: "), "{why}");
    assert_eq!(imported.sheets.len(), 1);

    let rig = Rig::json(EN, NL);
    rig.damage(Kind::Sheet, &dutch("lang/nl.json"), b"{");
    let imported = run(&rig);
    assert_eq!((imported.sheets.len(), imported.failed.len()), (1, 1));

    let rig = Rig::new(
        "laravel-json",
        "lang/{locale}.json",
        &[("lang/en.json", EN)],
    );
    let imported = run(&rig);
    assert_eq!(imported.sheets[1], came(&dutch("lang/nl.json"), [&[]; 3]));
    rig.kv.kv.fail_next(StoreError::unavailable("away"));
    assert_eq!(run(&rig).sheets, []);
}
