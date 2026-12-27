use lunarlight_files::{Below, FilesError, FilesErrorKind};
use serde_json::{Value, json};

use crate::testing::{ENGLISH, PHP, Scripted, all, by, call, files, reef};

/// Two catalogs that take any key, and none that a file's name starts.
const TWO: &str = "[project]\nsource = \"en\"\n\
                   [[catalog]]\nformat = \"icu-json\"\npath = \"web/{locale}.json\"\n\
                   [[catalog]]\nformat = \"i18next\"\npath = \"app/{locale}.json\"\n";

#[test]
fn a_key_is_added_and_nothing_else_is_written() {
    let files = files(&[]);
    let mut expected = all(&files);
    let reef = reef("", &files);
    let locked = json!({ "key": "auth.locked", "text": "Your account is locked." });
    let told = call(&reef, "add", locked);
    assert!(!told.failed, "{told:?}");
    assert_eq!(
        told.data,
        json!({
            "key": "auth.locked",
            "catalog": "lang/en/auth.php",
            "untranslated": ["nl", "de"],
        })
    );
    assert_eq!(
        told.words,
        "The key is added with its source text, and nothing else of the catalog was changed. Ask \
         for it in the code now, as the project does elsewhere. It is not translated yet into the \
         languages of `untranslated`."
    );
    // The keys of the file are sorted, and so is the new one.
    let after = PHP.replace(
        "    'wait'",
        "    'locked' => 'Your account is locked.',\n    'wait'",
    );
    expected.insert("lang/en/auth.php".to_owned(), Some(after));
    assert_eq!(all(&files), expected);

    // It is found at once.
    let told = call(&reef, "search", json!({ "words": "account locked" }));
    assert_eq!(told.data["keys"][0]["key"], "auth.locked");
}

#[test]
fn a_plural_is_added_in_the_categories_of_the_source_language() {
    let files = files(&[]);
    let reef = reef("", &files);
    let plural = json!({ "other": ":count days", "one": "A day" });
    let told = call(
        &reef,
        "add",
        json!({ "key": "auth.days", "plural": plural }),
    );
    assert!(!told.failed, "{told:?}");
    let written = all(&files)["lang/en/auth.php"].clone().unwrap();
    assert!(
        written.contains("'days' => 'A day|:count days',"),
        "{written}"
    );
}

#[test]
fn a_description_is_told_to_be_lost_where_the_catalog_has_no_place_for_it() {
    let reef_of = |format: &str| {
        let config = format!(
            "[project]\nsource = \"en\"\n[[catalog]]\nformat = \"{format}\"\npath = \"l/{{locale}}.json\"\n"
        );
        let files = files(&[("l/en.json", "{\n  \"@@locale\": \"en\"\n}\n")]);
        by(&config, &files, Scripted::default())
    };
    let new = json!({ "key": "save", "text": "Save", "description": "On the button." });
    let added = "The key is added with its source text, and nothing else of the catalog was \
                 changed. Ask for it in the code now, as the project does elsewhere.";
    assert_eq!(call(&reef_of("arb"), "add", new.clone()).words, added);
    let lost = "The catalog's format has no place for a description, so none is kept.";
    assert_eq!(
        call(&reef_of("icu-json"), "add", new).words,
        format!("{added} {lost}")
    );
    let none = json!({ "key": "save", "text": "Save" });
    assert_eq!(call(&reef_of("icu-json"), "add", none).words, added);
}

/// What `asked` is refused with, in a project of `config` and `more` files,
/// of which none is changed.
fn refused(config: Option<&str>, more: &[(&str, &str)], asked: Value) -> Value {
    let files = files(more);
    let before = all(&files);
    let reef = match config {
        Some(config) => by(config, &files, Scripted::default()),
        None => reef("", &files),
    };
    let told = call(&reef, "add", asked);
    assert!(told.failed, "{told:?}");
    assert_eq!(all(&files), before);
    told.data
}

#[test]
fn each_refusal_says_why_and_writes_nothing() {
    let web = [("web/en.json", "{}\n"), ("app/en.json", "{}\n")];
    let both = json!(["web/en.json", "app/en.json"]);
    for (config, more, asked, data) in [
        (
            None,
            &[][..],
            json!({ "key": "auth.failed", "text": "Something else", "meant": true }),
            json!({ "refused": "there", "catalogs": ["lang/en/auth.php"] }),
        ),
        (
            None,
            &[],
            json!({ "key": "Save invoice", "text": "Save the invoices" }),
            json!({
                "refused": "similar",
                "similar": [{
                    "key": "Save the invoice",
                    "catalog": "lang/en.json",
                    "text": "Save the invoice",
                    "percent": 94,
                }],
            }),
        ),
        (
            None,
            &[],
            json!({ "key": "auth.new", "text": " " }),
            json!({ "refused": "empty" }),
        ),
        (
            None,
            &[],
            json!({ "key": "auth.new", "text": "a", "plural": { "one": "a" } }),
            json!({ "refused": "text" }),
        ),
        (
            None,
            &[],
            json!({ "key": "auth.new" }),
            json!({ "refused": "text" }),
        ),
        (
            None,
            &[],
            json!({ "key": "auth.new", "plural": { "other": ":count days" } }),
            json!({
                "refused": "unsound",
                "found": [{
                    "code": "plurals",
                    "fails": true,
                    "when": "one",
                    "what": "there is no text for `one`",
                }],
            }),
        ),
        (
            None,
            &[],
            json!({ "key": "auth.failed.more", "text": "More", "catalog": "lang/en/auth.php" }),
            json!({
                "refused": "unwritable",
                "why": [{
                    "path": "lang/en/auth.php",
                    "what": "`auth.failed.more` cannot be written: another message is where its name leads",
                }],
            }),
        ),
        (
            Some(TWO),
            &web,
            json!({ "key": "new", "text": "New" }),
            json!({ "refused": "ambiguous", "catalogs": both }),
        ),
        (
            Some(TWO),
            &web,
            json!({ "key": "new", "text": "New", "catalog": "../../etc/passwd" }),
            json!({ "refused": "no_such_catalog", "catalogs": both }),
        ),
        (
            Some(TWO),
            &[("web/en.json", "{}\n"), ("app/en.json", "[]")],
            json!({ "key": "new", "text": "New" }),
            json!({ "refused": "unread", "unread": [{ "path": "app/en.json", "what": "WHAT" }] }),
        ),
    ] {
        let mut told = refused(config, more, asked);
        if data["unread"].is_array() {
            told["unread"][0]["what"] = json!("WHAT");
        }
        assert_eq!(told, data);
    }
    assert!(!ENGLISH.contains("invoices"));
}

#[test]
fn a_similar_text_is_added_where_it_is_meant() {
    let files = files(&[]);
    let reef = reef("", &files);
    let new = json!({ "key": "Save all", "text": "Save the invoices", "meant": true });
    let told = call(&reef, "add", new);
    assert!(!told.failed, "{told:?}");
    let expected = ENGLISH.replacen(
        "    \"Save the",
        "    \"Save all\": \"Save the invoices\",\n    \"Save the",
        1,
    );
    assert_eq!(
        all(&files)["lang/en.json"].as_deref(),
        Some(expected.as_str())
    );
}

#[test]
fn no_more_than_fifty_catalogs_are_named() {
    let modules: Vec<String> = (0..51).map(|at| format!("m{at}/en.json")).collect();
    let modules: Vec<(&str, &str)> = modules.iter().map(|path| (path.as_str(), "{}\n")).collect();
    let config = "[project]\nsource = \"en\"\n\
                  [[catalog]]\nformat = \"icu-json\"\npath = \"*/{locale}.json\"\n";
    let data = refused(
        Some(config),
        &modules,
        json!({ "key": "new", "text": "New" }),
    );
    assert_eq!(data["catalogs"].as_array().unwrap().len(), 50);
}

#[test]
fn a_catalog_that_cannot_be_read_now_takes_nothing() {
    let files = files(&[]);
    let reef = reef("", &files);
    let path = Below::new("lang/en.json").unwrap();
    files.fail_next(FilesError::new(FilesErrorKind::Refused, &path, "no"));
    let told = call(&reef, "add", json!({ "key": "Pay", "text": "Pay" }));
    assert_eq!(
        (told.failed, &told.data["refused"]),
        (true, &json!("unread"))
    );
}
