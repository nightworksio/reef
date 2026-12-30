//! Edits made at once, their files written all or none.

use lunarlight_testkit::Fails;

use super::*;

#[test]
fn edits_of_one_catalog_are_written_together() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let edits = [
        written("Bye", "Doei", None),
        written("Paid on :date", "Betaald op :date", None),
    ];
    let made = edited(&config, &files, &person(&["translator"]), &edits);
    assert_eq!(made.edits, [written_in("reviewed"), written_in("reviewed")]);
    assert_eq!(
        paths(&made),
        [".reef/memory/en-nl.jsonl", SIDECAR, "lang/nl.json"]
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        // New keys come where the source has them, whichever was written first.
        "{\n    \"Hello\": \"Hallo\",\n    \"Paid on :date\": \"Betaald op :date\",\n    \"Bye\": \"Doei\"\n}\n"
    );
}

/// Has `files` refuse to write the file at `path`, and no other call.
fn refusing(files: &FakeFiles, path: &str) {
    let path = Below::new(path).unwrap();
    let refused = FilesError::new(FilesErrorKind::Refused, &path, "read-only");
    files.fail_writes(&path, Fails::Always, refused);
}

#[test]
fn of_two_edits_that_read_the_same_the_first_written_wins_and_the_other_writes_nothing() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let ana = made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    let bo = made(
        &config,
        &files,
        &named("bo", &["translator"]),
        &[written("Bye", "Dag", None)],
    );
    assert_eq!(now(commit(&files, &bo.files)), Ok(()));
    assert_eq!(
        now(commit(&files, &ana.files)),
        Err(Uncommitted::Changed(".reef/memory/en-nl.jsonl".to_owned()))
    );
    assert_eq!(
        text(&files, "lang/nl.json").unwrap(),
        "{\n    \"Hello\": \"Hallo\",\n    \"Bye\": \"Dag\"\n}\n"
    );
    assert_eq!(
        text(&files, SIDECAR).unwrap(),
        line("Bye", "reviewed", "person:bo", Some("Dag"))
    );
}

#[test]
fn a_record_that_cannot_be_written_leaves_its_catalog_and_the_memory_as_they_were() {
    let config = config("");
    let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
    let made = made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    refusing(&files, SIDECAR);
    assert_eq!(
        now(commit(&files, &made.files)),
        Err(Uncommitted::Unwritten {
            path: SIDECAR.to_owned(),
            why: format!("it cannot be written: {SIDECAR}: the platform refused: read-only"),
        })
    );
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    assert_eq!(text(&files, SIDECAR), None);
    // The memory was written first, and is taken back.
    assert_eq!(text(&files, ".reef/memory/en-nl.jsonl"), None);
    // A memory that was there is put back as it was.
    let memory = r#"{"source":"Hello","target":"Hallo","key":"Hello","origin":"human:ana","state":"reviewed","at":"2026-12-01T00:00:00Z"}
"#;
    let files = self::files(&[
        ("lang/en.json", ENGLISH),
        ("lang/nl.json", DUTCH),
        (".reef/memory/en-nl.jsonl", memory),
    ]);
    let made = self::made(
        &config,
        &files,
        &person(&["translator"]),
        &[written("Bye", "Doei", None)],
    );
    refusing(&files, "lang/nl.json");
    let refused = now(commit(&files, &made.files));
    assert!(
        matches!(refused, Err(Uncommitted::Unwritten { .. })),
        "{refused:?}"
    );
    assert_eq!(text(&files, ".reef/memory/en-nl.jsonl").unwrap(), memory);
    assert_eq!(text(&files, SIDECAR), None);
    assert_eq!(text(&files, "lang/nl.json").unwrap(), DUTCH);
    // A path that leads out of the project is no file to write.
    let outside = [crate::project::Written {
        path: "../x".to_owned(),
        before: None,
        after: Vec::new(),
    }];
    assert_eq!(
        now(commit(&files, &outside)),
        Err(Uncommitted::Changed("../x".to_owned()))
    );
}

#[test]
fn edits_of_two_catalogs_of_one_language_are_each_written_in_their_own() {
    let text = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
                [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n\
                [[catalog]]\nformat = \"laravel-json\"\npath = \"shop/{locale}.json\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let files = files(&[
        ("lang/en.json", "{\n    \"Bye\": \"Bye\"\n}\n"),
        ("shop/en.json", "{\n    \"Pay\": \"Pay\"\n}\n"),
    ]);
    let shop = Edit {
        path: "shop/nl.json".to_owned(),
        ..written("Pay", "Betaal", None)
    };
    let edits = [written("Bye", "Doei", None), shop];
    let made = edited(&config, &files, &person(&["translator"]), &edits);
    assert_eq!(made.edits, [written_in("reviewed"), written_in("reviewed")]);
    let read = |path: &str| self::text(&files, path).unwrap();
    assert_eq!(read("lang/nl.json"), "{\n  \"Bye\": \"Doei\"\n}\n");
    assert_eq!(read("shop/nl.json"), "{\n  \"Pay\": \"Betaal\"\n}\n");
}

#[test]
fn a_language_s_style_guide_is_found_however_the_edit_spells_it() {
    let text = "[project]\nsource = \"en\"\nlocales = [\"he\"]\n\n\
                [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n\
                [checks]\nformality = \"warn\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let guide = "+++\nformality = \"formal\"\n[markers]\ninformal = [\"אתה\"]\n+++\n";
    let files = files(&[("lang/en.json", ENGLISH), (".reef/style/he.md", guide)]);
    // `iw` is how `he` was once written.
    let spelled = Edit {
        locale: locale("iw"),
        path: "lang/he.json".to_owned(),
        ..written("Bye", "אתה הולך", None)
    };
    let made = edited(&config, &files, &person(&["translator"]), &[spelled]);
    let [Edited::Written { warnings, .. }] = made.edits.as_slice() else {
        panic!("{:?}", made.edits);
    };
    let checks: Vec<Check> = warnings.iter().map(|warning| warning.check).collect();
    assert_eq!(checks, [Check::Formality]);
}
