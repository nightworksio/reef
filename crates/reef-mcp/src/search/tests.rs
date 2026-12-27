use serde_json::json;

use crate::testing::{SECRET, Scripted, by, call, each, files, reef};

#[test]
fn a_key_is_found_by_words_in_it_in_its_text_and_in_a_translation() {
    let reef = reef("", &files(&[]));
    let found = |words: &str, locale: Option<&str>| {
        let told = call(
            &reef,
            "search",
            json!({ "words": words, "locale": locale.unwrap_or("en") }),
        );
        assert!(!told.failed);
        let keys = each(&told.data["keys"], "key");
        assert_eq!(told.data["found"], json!(keys.len()));
        keys.into_iter()
            .map(|key| key.as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(found("auth.failed", None), ["auth.failed"]);
    assert_eq!(found("CREDENTIALS match", None), ["auth.failed"]);
    assert_eq!(found("credentials seconds", None), [""; 0]);
    assert_eq!(found("opslaan", None), [""; 0]);
    assert_eq!(found("opslaan", Some("NL")), ["Save"]);
    // A word of its key and one of its translation.
    assert_eq!(found("save opslaan", Some("nl")), ["Save"]);
    assert_eq!(found("opslaan", Some("de")), [""; 0]);
    assert_eq!(found("  ", None), [""; 0]);
}

#[test]
fn a_key_is_answered_with_its_catalog_and_texts() {
    let reef = reef("", &files(&[]));
    let told = call(
        &reef,
        "search",
        json!({ "words": "opslaan", "locale": "nl" }),
    );
    assert_eq!(told.words, "1 key was found.");
    assert_eq!(
        told.data,
        json!({
            "found": 1,
            "keys": [{
                "key": "Save",
                "catalog": "lang/en.json",
                "source": [{ "text": "Save" }],
                "translation": [{ "text": "Opslaan" }],
            }],
            "next": null,
            "unread": [],
        })
    );
    let none = call(&reef, "search", json!({ "words": "refund" }));
    assert_eq!(
        none.words,
        "0 keys were found. Try fewer words, or one of them. If no key says it, add one."
    );
}

#[test]
fn the_nearest_is_first_and_a_page_says_where_the_next_starts() {
    let english =
        r#"{"a": "the changes you save", "b": "Save the changes", "c": "Save", "d": "save"}"#;
    let reef = reef("", &files(&[("lang/en.json", english)]));
    let keys = |arguments: serde_json::Value| {
        let told = call(&reef, "search", arguments);
        let keys: Vec<_> = each(&told.data["keys"], "key")
            .into_iter()
            .cloned()
            .collect();
        (json!(keys), told.data["next"].clone(), told.words)
    };
    let (first, next, words) = keys(json!({ "words": "save", "most": 3 }));
    assert_eq!((first, next), (json!(["c", "d", "a"]), json!(3)));
    assert!(
        words.starts_with("4 keys were found. These are not all"),
        "{words}"
    );
    let (rest, next, words) = keys(json!({ "words": "save", "from": 3 }));
    assert_eq!((rest, next), (json!(["b"]), json!(null)));
    assert_eq!(words, "4 keys were found.");
    let (past, next, _) = keys(json!({ "words": "save", "from": 9 }));
    assert_eq!((past, next), (json!([]), json!(null)));
    // Beside each other before apart.
    let (order, ..) = keys(json!({ "words": "the changes" }));
    assert_eq!(order, json!(["a", "b"]));
    let (order, ..) = keys(json!({ "words": "save the" }));
    assert_eq!(order, json!(["b", "a"]));
}

#[test]
fn twenty_are_answered_unless_somebody_says() {
    let texts: Vec<String> = (0..25).map(|at| format!("\"k{at}\": \"Save\"")).collect();
    let english = format!("{{{}}}", texts.join(","));
    let reef = reef("", &files(&[("lang/en.json", &english)]));
    let told = call(&reef, "search", json!({ "words": "save" }));
    assert_eq!(told.data["keys"].as_array().unwrap().len(), 20);
    assert_eq!(
        (&told.data["found"], &told.data["next"]),
        (&json!(25), &json!(20))
    );
}

#[test]
fn a_catalog_that_does_not_read_is_said_and_a_glossary_that_does_not_stops_it() {
    let reef_of = |path: &str, text: &str| reef("", &files(&[(path, text)]));
    let told = call(
        &reef_of("lang/en/page.php", "<?php return [;"),
        "search",
        json!({ "words": "save" }),
    );
    assert_eq!(told.data["unread"][0]["path"], "lang/en/page.php");
    assert!(
        told.words.ends_with("were not searched: `unread`."),
        "{}",
        told.words
    );
    let told = call(
        &reef_of(".reef/glossary.toml", "x"),
        "search",
        json!({ "words": "save" }),
    );
    assert!(told.failed);
    assert_eq!(told.data["refused"], "unread");
    assert_eq!(told.data["path"], ".reef/glossary.toml");
}

#[test]
fn a_secret_of_the_process_is_withheld_from_what_is_found() {
    let english = json!({ "a": format!("the key is {SECRET}") }).to_string();
    let reef = reef("", &files(&[("lang/en.json", &english)]));
    let told = call(&reef, "search", json!({ "words": "key is" }));
    assert_eq!(
        told.data["keys"][0]["source"][0]["text"],
        "the key is [REDACTED]"
    );
}

#[test]
fn a_file_of_every_language_is_searched_in_the_one_asked() {
    let config = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\
                  [[catalog]]\nformat = \"xcstrings\"\npath = \"App/L.xcstrings\"\n";
    let strings = json!({
        "sourceLanguage": "en", "version": "1.0",
        "strings": { "Save": { "localizations": {
            "en": { "stringUnit": { "state": "translated", "value": "Save" } },
            "nl": { "stringUnit": { "state": "translated", "value": "Opslaan" } },
        } } },
    });
    let files = files(&[("App/L.xcstrings", &strings.to_string())]);
    let reef = by(config, &files, Scripted::default());
    let told = call(
        &reef,
        "search",
        json!({ "words": "opslaan", "locale": "nl" }),
    );
    assert_eq!(told.data["found"], json!(1));
    let told = call(&reef, "search", json!({ "words": "opslaan" }));
    assert_eq!(told.data["found"], json!(0));
}
