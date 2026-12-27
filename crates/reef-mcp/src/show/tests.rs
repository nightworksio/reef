use serde_json::{Value, json};

use crate::testing::{Scripted, by, call, each, files, reef};

const GLOSSARY: &str = "[[term]]\nsource = \"credentials\"\nlocale.nl = \"gegevens\"\n";

/// The translation of `shown` into `locale`.
fn translation(shown: &Value, locale: &str) -> Value {
    let every = shown["catalogs"][0]["translations"].as_array().unwrap();
    let found = every.iter().find(|one| one["locale"] == locale);
    found.unwrap().clone()
}

#[test]
fn a_key_is_shown_with_its_texts_where_they_stand_and_where_it_is_used() {
    let dutch = "<?php\n\nreturn [\n    'failed' => 'Deze gegevens kloppen niet.',\n];\n";
    let memory = "{\"source\":\"These credentials do not match :user.\",\"target\":\"Deze gegevens horen niet bij :user.\",\"origin\":\"human\",\"at\":\"2026-12-01T00:00:00Z\"}\n";
    let files = files(&[
        ("lang/nl/auth.php", dutch),
        (".reef/memory/en-nl.jsonl", memory),
    ]);
    let reef = reef("", &files);
    let told = call(&reef, "show", json!({ "key": "auth.failed" }));
    assert!(!told.failed);
    assert_eq!(
        told.words,
        "The key, where each of its translations stands, and where the code uses it."
    );
    let data = &told.data;
    assert_eq!(data["key"], "auth.failed");
    assert_eq!(data["catalogs"][0]["catalog"], "lang/en/auth.php");
    let source = json!([{ "text": "These credentials do not match :name." }]);
    assert_eq!(data["catalogs"][0]["source"], source);
    assert_eq!(data["uses"], json!(1));
    assert_eq!(data["used"][0]["path"], "app/Login.php");
    assert_eq!(data["used"][0]["line"], json!(3));
    let nl = translation(data, "nl");
    assert_eq!(nl["path"], "lang/nl/auth.php");
    assert_eq!(nl["stands"], "machine");
    assert_eq!(
        nl["text"],
        json!([{ "text": "Deze gegevens kloppen niet." }])
    );
    assert_eq!(each(&nl["found"], "code"), ["placeholders"]);
    assert_eq!(nl["found"][0]["fails"], json!(true));
    assert_eq!(
        nl["memory"][0]["translation"][0]["text"],
        "Deze gegevens horen niet bij :name."
    );
    let de = translation(data, "de");
    assert_eq!(
        (&de["stands"], &de["text"]),
        (&json!("missing"), &Value::Null)
    );
    assert_eq!((&de["found"], &de["memory"]), (&Value::Null, &json!([])));
}

#[test]
fn the_glossary_is_told_for_no_more_than_five_languages() {
    let shown = |locales: &str, asked: Value| {
        let config = format!(
            "[project]\nsource = \"en\"\nlocales = [{locales}]\n\
             [[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{{locale}}/*.php\"\n"
        );
        let files = files(&[(".reef/glossary.toml", GLOSSARY)]);
        let reef = by(&config, &files, Scripted::default());
        let told = call(&reef, "show", asked);
        translation(&told.data, "nl")["glossary"].clone()
    };
    let five = "\"nl\", \"de\", \"fr\", \"es\", \"it\"";
    let six = "\"nl\", \"de\", \"fr\", \"es\", \"it\", \"pl\"";
    let term = shown(five, json!({ "key": "auth.failed" }));
    assert_eq!(term[0]["source"], "credentials");
    assert_eq!(term[0]["use"], "gegevens");
    assert_eq!(shown(six, json!({ "key": "auth.failed" })), Value::Null);
    let one = json!({ "key": "auth.failed", "locales": ["nl"] });
    assert_eq!(shown(six, one)[0]["use"], "gegevens");
}

#[test]
fn the_glossary_is_told_whatever_the_project_tells_its_engines() {
    let files = files(&[(".reef/glossary.toml", GLOSSARY)]);
    let reef = reef("[context]\nlevel = 0\n", &files);
    let told = call(&reef, "show", json!({ "key": "auth.failed" }));
    let glossary = &translation(&told.data, "nl")["glossary"];
    assert_eq!(glossary[0]["use"], "gegevens");
}

#[test]
fn only_the_languages_and_the_catalog_asked_for_are_shown() {
    let config = "[project]\nsource = \"en\"\nlocales = [\"nl\", \"de\"]\n\
                  [[catalog]]\nformat = \"i18next\"\npath = \"web/{locale}.json\"\n\
                  [[catalog]]\nformat = \"i18next\"\npath = \"app/{locale}.json\"\n";
    let files = files(&[
        ("web/en.json", "{\"save\": \"Save\"}"),
        ("app/en.json", "{\"save\": \"Keep\"}"),
        ("app/nl.json", "{\"save\": \"Bewaren\"}"),
    ]);
    let reef = by(config, &files, Scripted::default());
    let both = call(&reef, "show", json!({ "key": "save", "locales": ["nl"] })).data;
    assert_eq!(
        each(&both["catalogs"], "catalog"),
        ["web/en.json", "app/en.json"]
    );
    for shown in both["catalogs"].as_array().unwrap() {
        assert_eq!(each(&shown["translations"], "locale"), ["nl"]);
    }
    assert_eq!(
        both["catalogs"][0]["translations"][0]["path"],
        "web/nl.json"
    );
    let one = call(
        &reef,
        "show",
        json!({ "key": "save", "catalog": "app/en.json" }),
    )
    .data;
    assert_eq!(each(&one["catalogs"], "catalog"), ["app/en.json"]);
    for asked in [
        json!({ "key": "save", "catalog": "../app/en.json" }),
        json!({ "key": "nothing" }),
    ] {
        let told = call(&reef, "show", asked);
        assert!(told.failed);
        assert_eq!(told.data, json!({ "refused": "no_such_key", "unread": [] }));
    }
}

#[test]
fn a_key_in_conflict_says_so_and_a_record_that_does_not_read_says_nothing() {
    let sidecar = ".reef/state/nl/lang/nl.json.jsonl";
    let stands = |record: &str| {
        let files = files(&[(sidecar, record)]);
        let told = call(&reef("", &files), "show", json!({ "key": "Save" }));
        translation(&told.data, "nl")["stands"].clone()
    };
    let moved =
        "{\"key\":\"Save\",\"state\":\"machine\"}\n{\"key\":\"Save\",\"state\":\"reviewed\"}\n";
    assert_eq!(stands(moved), "conflict");
    assert_eq!(stands("no record\n"), Value::Null);
}

#[test]
fn a_key_no_code_asks_for_and_one_asked_for_everywhere_are_said() {
    let code = format!("<?php\n{}", "__('auth.failed');\n".repeat(23));
    let reef = reef("", &files(&[("app/More.php", &code)]));
    let told = call(&reef, "show", json!({ "key": "Save the invoice" }));
    assert!(
        told.words
            .ends_with("no place in the code that a scan finds using it.")
    );
    let told = call(&reef, "show", json!({ "key": "auth.failed" }));
    assert!(
        told.words
            .ends_with("Not every place is named: `uses` says how many there are.")
    );
    assert_eq!(told.data["used"].as_array().unwrap().len(), 20);
}

#[test]
fn a_memory_that_does_not_read_is_refused() {
    let files = files(&[(".reef/memory/en-nl.jsonl", "{}\n")]);
    let told = call(&reef("", &files), "show", json!({ "key": "Save" }));
    assert!(told.failed);
    assert_eq!(told.data["path"], ".reef/memory/en-nl.jsonl");
}

#[test]
fn a_catalog_that_does_not_read_is_named_where_a_key_is_not_found() {
    let files = files(&[("lang/en/page.php", "<?php return [;")]);
    let told = call(&reef("", &files), "show", json!({ "key": "page.title" }));
    assert_eq!(told.data["refused"], "no_such_key");
    assert_eq!(each(&told.data["unread"], "path"), ["lang/en/page.php"]);
}

#[test]
fn no_more_than_five_catalogs_are_shown() {
    let modules: Vec<(String, String)> = (0..6)
        .map(|at| (format!("m{at}/en.json"), "{\"save\": \"Save\"}".to_owned()))
        .collect();
    let modules: Vec<(&str, &str)> = modules
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let config = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\
                  [[catalog]]\nformat = \"i18next\"\npath = \"*/{locale}.json\"\n";
    let reef = by(config, &files(&modules), Scripted::default());
    let told = call(&reef, "show", json!({ "key": "save" }));
    assert_eq!(told.data["catalogs"].as_array().unwrap().len(), 5);
}
