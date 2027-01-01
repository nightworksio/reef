//! A sync whose files are written as one commit, by its caller.

use lunarlight_testkit::answered;
use reef_store::{Kind, read_by};

use crate::rig::{Rig, dutch, english, of, put};
use crate::{held, standing};

const EN: &str = "{\n    \"a\": \"A\",\n    \"b\": \"B\"\n}\n";
const NL: &str = "lang/nl.json";
const SIDECAR: &str = ".reef/state/nl/lang/nl.json.jsonl";

/// A project in step, and a text and a move on each side since.
fn moved() -> Rig {
    let rig = Rig::json(EN, "{\n    \"a\": \"Aap\",\n    \"b\": \"Beer\"\n}\n");
    rig.settle();
    let nl = dutch(NL);
    rig.store(&nl, "a", Some(held("Ape")));
    rig.move_store(&nl, "a", Some(&of("Ape", standing("reviewed", 3))));
    rig.write(NL, &rig.text(NL).unwrap().replace("Beer", "Beest"));
    rig
}

#[test]
fn what_is_gathered_and_committed_is_what_a_sync_writes() {
    let (one, each) = (moved(), moved());
    each.settle();
    let before = one.text(NL);
    let gathered = one.gather();
    // No file is written yet, and each is named as it was read.
    assert_eq!(one.text(NL), before);
    let paths: Vec<&str> = gathered.files().iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, [NL, SIDECAR]);
    assert_eq!(gathered.files()[0].before, before);
    one.commit(&gathered);
    assert!(one.agree(gathered).is_settled());
    assert_eq!(one.all(), each.all());
    // In step, nothing is gathered.
    let gathered = one.gather();
    assert_eq!(gathered.files(), []);
    assert!(one.agree(gathered).is_settled());
    assert_eq!(one.all(), each.all());
}

#[test]
fn a_commit_that_is_not_made_loses_no_edit() {
    let rig = moved();
    for _ in 0..2 {
        // Dropped, as the forge refused it.
        assert_ne!(rig.gather().files(), []);
    }
    let nl = dutch(NL);
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Ape"));
    assert_eq!(rig.stored(&nl, "b").as_deref(), Some("Beest"));
    assert!(rig.text(NL).unwrap().contains("Aap"));
    assert_eq!(rig.queued(), []);
    rig.settle();
    assert!(rig.text(NL).unwrap().contains("Ape"));
    assert_eq!(rig.stored(&nl, "a").as_deref(), Some("Ape"));
}

#[test]
fn a_conflict_waits_once_the_files_are_written() {
    let rig = moved();
    rig.write(NL, &rig.text(NL).unwrap().replace("Aap", "Gorilla"));
    let gathered = rig.gather();
    assert_eq!(rig.queued(), []);
    rig.commit(&gathered);
    let synced = rig.agree(gathered);
    assert!(!synced.is_settled() && synced.failed.is_empty());
    let sides = ["Aap", "Gorilla", "Ape"].map(|text| Some(text.to_owned()));
    assert_eq!(rig.sides(), sides);
}

#[test]
fn two_languages_of_one_file_are_written_as_one() {
    let catalog = "{\"sourceLanguage\":\"en\",\"strings\":{\"Hi\":{}},\"version\":\"1.0\"}\n";
    let mut rig = Rig::new("xcstrings", "App.xcstrings", &[("App.xcstrings", catalog)]);
    let text = "[project]\nsource = \"en\"\nlocales = [\"nl\", \"de\"]\ntruth = \"hybrid\"\n\
                [[catalog]]\nformat = \"xcstrings\"\npath = \"App.xcstrings\"\n";
    rig.config = reef_config::read("reef.toml", text).unwrap();
    rig.sync();
    for (locale, text) in [("nl", "Hoi"), ("de", "Hallo")] {
        let sheet = reef_workflow::Sheet {
            path: "App.xcstrings".to_owned(),
            locale: crate::locale(locale),
        };
        rig.store(&sheet, "Hi", Some(held(text)));
    }
    let gathered = rig.gather();
    let files = gathered.files().iter();
    let catalogs: Vec<_> = files
        .filter(|file| file.path.as_str() == "App.xcstrings")
        .collect();
    assert_eq!(catalogs.len(), 1, "{gathered:?}");
    assert_eq!(catalogs[0].before.as_deref(), Some(catalog));
    for text in ["Hoi", "Hallo"] {
        assert!(catalogs[0].after.contains(text), "{}", catalogs[0].after);
    }
    rig.commit(&gathered);
    assert!(rig.agree(gathered).is_settled());
    let after = rig.all();
    rig.settle();
    assert_eq!(rig.all(), after);
}

#[test]
fn the_sidecar_of_a_new_file_is_named_before_it() {
    let source = "The first.\n\nThe second.\n";
    let docs = "docs/*.md\"\nlayout = \"directory";
    let rig = Rig::new("markdown", docs, &[("docs/a.md", source)]);
    rig.settle();
    let sheets = reef_store::Sheets::new(rig.kv.kv.as_ref(), crate::rig::space());
    let stored = answered(sheets.read(&english("docs/a.md"))).unwrap();
    let stored = stored.unwrap();
    let (key, first) = stored.messages.iter().next().unwrap();
    let mut first = first.clone();
    first.message.variants[0].text = "Vertaald.".to_owned();
    rig.store(&dutch("docs/nl/a.md"), key.as_str(), Some(first));
    let gathered = rig.gather();
    let paths: Vec<&str> = gathered.files().iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, [".reef/state/nl/docs/nl/a.md.jsonl", "docs/nl/a.md"]);
    rig.commit(&gathered);
    assert!(rig.agree(gathered).is_settled());
}

#[test]
fn a_sidecar_without_a_record_is_to_be_taken_away() {
    let rig = moved();
    rig.settle();
    let nl = dutch(NL);
    rig.store(&nl, "a", None);
    rig.move_store(&nl, "a", None);
    rig.settle();
    let left = rig.text(SIDECAR);
    // Whatever record is left is of `b`, and goes with it.
    rig.store(&nl, "b", None);
    if rig.stand(&nl, "b")[0].is_some() {
        rig.move_store(&nl, "b", None);
    }
    let gathered = rig.gather();
    let sidecar = gathered
        .files()
        .iter()
        .find(|file| file.path.as_str() == SIDECAR);
    assert_eq!(
        sidecar.map(|file| file.after.as_str()),
        left.as_ref().map(|_| "")
    );
    rig.commit(&gathered);
    assert!(rig.agree(gathered).is_settled());
    assert_eq!(rig.text(SIDECAR), None);
}

#[test]
fn what_cannot_be_ended_is_said_and_found_again() {
    // Another sync ended first.
    let rig = moved();
    let gathered = rig.gather();
    rig.commit(&gathered);
    put(
        &rig.kv.kv,
        Kind::Base,
        &dutch(NL),
        br#"{"sheet":{"messages":[]}}"#,
    );
    let synced = rig.agree(gathered);
    let why = [(
        dutch(NL),
        "another sync came between; sync again".to_owned(),
    )];
    assert_eq!(synced.failed, why);
    let ended = synced.sheets.iter().map(|one| one.sheet.clone());
    assert_eq!(ended.collect::<Vec<_>>(), [english("lang/en.json")]);
    rig.settle();
    // The store is away, which ends it for every catalog after.
    let rig = moved();
    rig.write("lang/en.json", &EN.replace("\"A\"", "\"An A\""));
    let gathered = rig.gather();
    rig.commit(&gathered);
    rig.stop_after(0);
    assert_eq!(rig.agree(gathered).failed.len(), 1);
}

#[test]
fn a_sidecar_that_does_not_read_gathers_nothing_of_its_sheet() {
    let rig = moved();
    rig.write(SIDECAR, "{");
    let gathered = rig.gather();
    assert_eq!(gathered.files(), []);
    assert_eq!(rig.agree(gathered).failed.len(), 1);
    // A store away gathers no file either.
    let rig = moved();
    rig.stop_after(0);
    assert_eq!(rig.gather().files(), []);
}

#[test]
fn a_sync_and_an_import_read_the_catalogs_and_what_goes_with_them() {
    let files = [("door/messages/en.toml", ""), ("README.md", "")];
    let rig = Rig::new("lunarlight", "door/messages/{locale}.toml", &files);
    assert_eq!(
        read_by(&rig.config, &rig.files.paths()),
        [
            ".reef/state/nl/door/messages/nl.toml.jsonl",
            "door/messages/catalog.toml",
            "door/messages/en.toml",
            "door/messages/nl.toml",
        ]
    );
}
