use serde_json::{Value, json};

use crate::testing::{call, each, files, reef};

const DUTCH: &str = "<?php\n\nreturn [\n    'failed' => 'Deze gegevens kloppen niet.',\n    'wait' => 'Wacht :seconds seconden.',\n];\n";

/// The codes of the findings `asked` is answered with.
fn codes(more: &str, asked: Value) -> (Vec<String>, Value, String) {
    let reef = reef(more, &files(&[("lang/nl/auth.php", DUTCH)]));
    let told = call(&reef, "check", asked);
    assert!(!told.failed);
    let codes = each(&told.data["findings"], "code");
    let codes = codes
        .into_iter()
        .map(|code| code.as_str().unwrap().to_owned());
    (codes.collect(), told.data, told.words)
}

#[test]
fn a_project_is_held_to_its_checks_and_each_finding_says_what_to_do() {
    let (found, data, words) = codes("", json!({ "locales": ["nl"] }));
    assert_eq!(found, ["placeholders", "missing", "unused", "unused"]);
    assert_eq!(
        words,
        "1 failure keeps this from passing the project's gate. What does not fail is worth a look."
    );
    assert_eq!((&data["fails"], &data["found"]), (&json!(1), &json!(4)));
    assert_eq!(
        data["findings"][0],
        json!({
            "code": "placeholders",
            "status": "fail",
            "what": "`auth.failed` in nl: `:name` is missing",
            "means": "the app fills in other values than the source asks for, or shows a placeholder as it is",
            "todo": "write each placeholder of the source as the source writes it",
            "path": "lang/nl/auth.php",
        })
    );
    assert_eq!(data["about"], Value::Null);
}

#[test]
fn the_keys_and_the_kind_asked_for_are_checked_alone() {
    let quiet = "[checks]\nhardcoded = \"off\"\n";
    let (found, data, words) = codes(
        quiet,
        json!({ "keys": ["auth.wait", "none"], "locales": ["nl"] }),
    );
    assert_eq!(found, ["unused"]);
    assert_eq!(
        data["findings"][0]["what"],
        "1 used by no code: `auth.wait`"
    );
    assert_eq!(data["unknown_keys"], json!(["none"]));
    assert_eq!(
        words,
        "Nothing here keeps the project from passing its gate. What does not fail is worth a look."
    );
    let (found, ..) = codes(quiet, json!({ "keys": ["auth.failed"], "locales": ["nl"] }));
    assert_eq!(found, ["placeholders"]);
    let (found, data, _) = codes(quiet, json!({ "code": "missing" }));
    assert_eq!(found, ["missing", "missing", "missing"]);
    assert_eq!(data["about"]["code"], "missing");
    assert_eq!(data["about"]["title"], "Missing translations");
    // A code is explained where nothing fails it, too.
    let (found, data, words) = codes(quiet, json!({ "code": "conflict" }));
    assert_eq!(found, [""; 0]);
    assert_eq!(data["about"]["todo"], "choose where it stands");
    assert_eq!(
        words,
        "Nothing here keeps the project from passing its gate."
    );
}

#[test]
fn findings_are_answered_a_page_at_a_time_the_failures_first() {
    let (found, data, words) = codes("", json!({ "locales": ["nl"], "most": 2 }));
    assert_eq!(
        (found.as_slice(), &data["next"]),
        (
            ["placeholders", "missing"].map(str::to_owned).as_slice(),
            &json!(2)
        )
    );
    assert!(
        words.ends_with("call it again with `from` set to `next`."),
        "{words}"
    );
    let (found, data, _) = codes("", json!({ "locales": ["nl"], "from": 2, "most": 3 }));
    assert_eq!((found.len(), &data["next"]), (2, &Value::Null));
}

#[test]
fn the_code_is_read_only_where_its_keys_are_checked() {
    let off = "[checks]\nunused = \"off\"\nunknown = \"off\"\nhardcoded = \"off\"\n";
    let (found, ..) = codes(off, json!({ "locales": ["nl"] }));
    assert_eq!(found, ["placeholders", "missing"]);
    let (found, ..) = codes(off, json!({ "locales": ["nl"], "keys": ["auth.wait"] }));
    assert_eq!(found, [""; 0]);
}

#[test]
fn more_than_one_failure_is_counted() {
    let dutch = DUTCH.replace(":seconds", "");
    let reef = reef("", &files(&[("lang/nl/auth.php", &dutch)]));
    let told = call(&reef, "check", json!({ "locales": ["nl"] }));
    assert!(
        told.words.starts_with("2 failures keep this from passing"),
        "{}",
        told.words
    );
}

/// What each finding of an answer says.
fn what(data: &Value) -> Vec<&Value> {
    each(&data["findings"], "what")
}

#[test]
fn a_key_the_code_asks_for_in_vain_is_said_and_can_be_asked_about() {
    let code = "<?php\n__('auth.typo');\n__('page.gone');\n";
    let reef = reef("", &files(&[("app/More.php", code)]));
    let told = call(&reef, "check", json!({ "code": "unknown" }));
    assert_eq!(
        what(&told.data),
        [
            "no catalog has `auth.typo` (line 2)",
            "no catalog has `page.gone` (line 3)"
        ]
    );
    assert_eq!(told.data["findings"][0]["path"], "app/More.php");
    assert_eq!(told.data["about"]["title"], "Unknown keys");
    let asked = json!({ "code": "unknown", "keys": ["page.gone"] });
    let told = call(&reef, "check", asked);
    assert_eq!(what(&told.data), ["no catalog has `page.gone` (line 3)"]);
    // One that is there is not lost with those that were not asked about.
    let asked = json!({ "code": "unknown", "keys": ["auth.wait"] });
    assert_eq!(what(&call(&reef, "check", asked).data), [""; 0]);
}

#[test]
fn a_text_reef_keeps_as_it_is_is_there_for_the_code_that_asks_for_it() {
    let joined = "<?php\n\nreturn [\n    'long' => 'One. '\n        .'Two.',\n];\n";
    let reef = reef(
        "",
        &files(&[
            ("lang/en/mail.php", joined),
            (
                "app/More.php",
                "<?php\n__('mail.long');\n__('mail.gone');\n",
            ),
        ]),
    );
    let told = call(&reef, "check", json!({ "code": "unknown" }));
    assert_eq!(what(&told.data), ["no catalog has `mail.gone` (line 3)"]);
}

#[test]
fn a_placeholder_is_read_by_what_the_code_passes() {
    let texts = |text: &str| format!("<?php\n\nreturn [\n    'took' => '{text}',\n];\n");
    let (english, dutch) = (texts("Took :nm"), texts("Duurde :nmin"));
    for (code, count) in [
        ("__('time.took', ['n' => $n]);", 0),
        ("__('time.took', $all);", 2),
    ] {
        let code = format!("<?php\n{code}\n");
        let reef = reef(
            "",
            &files(&[
                ("lang/en/time.php", &english),
                ("lang/nl/time.php", &dutch),
                ("app/Time.php", &code),
            ]),
        );
        let asked = json!({ "code": "placeholders", "locales": ["nl"] });
        let told = call(&reef, "check", asked);
        assert_eq!(what(&told.data).len(), count, "{code}: {}", told.data);
    }
}

#[test]
fn a_text_the_code_shows_is_told_and_is_of_no_key() {
    let view = "<p>Pay now</p>\n<p>{{ __('Save') }}</p>\n";
    let reef = reef("", &files(&[("resources/views/pay.blade.php", view)]));
    let told = call(&reef, "check", json!({ "code": "hardcoded" }));
    assert_eq!(
        what(&told.data),
        ["1 written in the code: `Pay now` (line 1)"]
    );
    assert_eq!(
        told.data["findings"][0]["path"],
        "resources/views/pay.blade.php"
    );
    assert_eq!(told.data["about"]["title"], "Hard-coded text");
    let asked = json!({ "code": "hardcoded", "keys": ["Save"] });
    assert_eq!(what(&call(&reef, "check", asked).data), [""; 0]);
}
