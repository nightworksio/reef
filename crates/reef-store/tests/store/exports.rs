//! Every catalog of a project, as its store has it exported.

use lunarlight_store::StoreError;
use lunarlight_testkit::answered;
use reef_store::Exports;

use crate::held;
use crate::rig::{Rig, dutch, english, space};

const NL: &str = "lang/nl.json";

/// The exports of `rig`, or why there are none.
fn read(rig: &Rig) -> Result<Exports<'_>, String> {
    let from = (&rig.files, &rig.kv, &space());
    answered(Exports::read(&rig.config, from, &rig.files.paths())).unwrap()
}

#[test]
fn each_file_the_store_holds_something_of_is_made_from_what_is_there() {
    let rig = Rig::json("{\n    \"a\": \"A\"\n}\n", "{}");
    assert_eq!(read(&rig).unwrap().paths(), Vec::<String>::new());
    rig.store(&english("lang/en.json"), "a", Some(held("A")));
    assert_eq!(read(&rig).unwrap().paths(), ["lang/en.json"]);
    rig.store(&dutch(NL), "a", Some(held("Aap")));
    let exports = read(&rig).unwrap();
    assert_eq!(exports.paths(), ["lang/en.json", NL]);
    let made = |path: &str, there: Option<&[u8]>| {
        let made = exports.make(path, there)?;
        Ok::<_, String>(made.map(|bytes| String::from_utf8(bytes).unwrap()))
    };
    let whole = "{\n  \"a\": \"Aap\"\n}\n";
    assert_eq!(made(NL, None).unwrap().as_deref(), Some(whole));
    // One that says it already keeps its bytes.
    let own = "{\"a\": \"Aap\"}";
    assert_eq!(
        made(NL, Some(own.as_bytes())).unwrap().as_deref(),
        Some(own)
    );
    assert_eq!(
        made(NL, Some(b"\xff")).unwrap_err(),
        "it is not UTF-8 text, which is all Reef writes"
    );
    assert!(made(NL, Some(b"{")).unwrap_err().contains("line 1"));
    // A file of no catalog is what it is.
    assert_eq!(made("README.md", Some(b"x")).unwrap().as_deref(), Some("x"));
    assert_eq!(
        format!("{exports:?}"),
        "Exports { files: [\"lang/en.json\", \"lang/nl.json\"], .. }"
    );
}

#[test]
fn what_cannot_be_read_exports_nothing() {
    let rig = Rig::json("{}", "{}");
    rig.kv.kv.fail_next(StoreError::unavailable("no answer"));
    assert!(read(&rig).unwrap_err().contains("no answer"));
    let files = [("door/messages/en.toml", "")];
    let rig = Rig::new("lunarlight", "door/messages/{locale}.toml", &files);
    let settings = crate::rig::below("door/messages/catalog.toml");
    let held = rig
        .files
        .hold_file(&settings, b"\xff", lunarlight_files::Kept::SHARED);
    held.unwrap();
    let why = read(&rig).unwrap_err();
    assert!(
        why.contains("it is read with `door/messages/catalog.toml`"),
        "{why}"
    );
}
