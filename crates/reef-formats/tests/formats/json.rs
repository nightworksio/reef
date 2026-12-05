use reef_formats::json::{Json, Value};

/// `text` with one string set, and then one taken out again.
fn set(text: &str, path: &[&str], to: &str) -> String {
    let mut json = Json::parse(text).expect("it is JSON");
    assert_eq!(json.to_string(), text, "it is kept");
    assert!(json.set(path, to), "{path:?} can be set in {text}");
    let written = json.to_string();
    let again = Json::parse(&written).expect("it is JSON still");
    assert!(again.texts().contains(&(path.to_vec(), to)), "{written}");
    written
}

fn removed(text: &str, path: &[&str]) -> String {
    let mut json = Json::parse(text).expect("it is JSON");
    json.remove(path);
    json.to_string()
}

#[test]
fn every_byte_is_kept() {
    for text in [
        "{}",
        " { } \n",
        "\u{feff}{\r\n\t\"a\" :  \"\\u00e9\\/\" ,\r\n\r\n\t\"b\": [1, {\"c\": \"d\"} ]\r\n}\r\n",
        "{\"a\":1e999,\"a\":null,\"c\":{\"d\":true,\"e\":{}}}",
    ] {
        assert_eq!(Json::parse(text).expect("it is JSON").to_string(), text);
    }
}

#[test]
fn a_value_is_found_by_its_name() {
    let json = Json::parse(r#"{"a": "old", "b": {"c": "d"}, "n": [ 1 ], "a": "new"}"#);
    let json = json.expect("it is JSON");
    let root = json.root();
    assert!(matches!(root.get("a"), Some(Value::Text(_, text)) if text == "new"));
    assert!(matches!(root.get("b"), Some(Value::Object(_))));
    assert!(matches!(root.get("n"), Some(Value::Other("[ 1 ]"))));
    assert!(root.get("c").is_none());
    let names: Vec<&str> = root.members().map(|(name, _)| name).collect();
    assert_eq!(names, ["b", "n", "a"]);
    assert_eq!(json.texts(), [(vec!["b", "c"], "d"), (vec!["a"], "new")]);
}

#[test]
fn what_is_not_json_is_an_error_with_its_line() {
    for (text, error) in [
        ("", "line 1: `{` was expected"),
        ("[]", "line 1: `{` was expected"),
        ("{\n\"a\" 1\n\n}", "line 2: `:` was expected"),
        ("{\n\"a\": }", "line 2: a value was expected"),
        ("{\n\"a\": \"b}", "line 2: a string was expected"),
        ("{\"a\": 1,\n}", "line 2: a name in quotes was expected"),
        ("{\"a\": 1\n\"b\": 2}", "line 2: `,` or `}` was expected"),
        ("{}\n\n{}", "line 3: the end of the file was expected"),
    ] {
        let found = Json::parse(text).expect_err(text).to_string();
        assert_eq!(found, error, "{text}");
    }
}

#[test]
fn objects_are_only_so_deep() {
    let deep = |depth: usize| "{\"a\":".repeat(depth - 1) + "{}" + &"}".repeat(depth - 1);
    assert_eq!(
        Json::parse(&deep(129)).expect_err("too deep").to_string(),
        "line 1: an object that is less deep was expected"
    );
    assert!(Json::parse(&deep(100_000)).is_err());
    assert!(Json::parse(&deep(128)).is_ok());
    let mut json = Json::parse("{}").expect("it is JSON");
    assert!(!json.set(&["a"; 129], "b"));
    assert_eq!(json.to_string(), "{}");
    assert!(json.set(&["a"; 128], "b"));
    assert!(Json::parse(&json.to_string()).is_ok());
}

#[test]
fn a_text_is_replaced_and_nothing_else() {
    assert_eq!(
        set("{ \"a\" : \"b\" ,\"c\":\"d\"}", &["a"], "e \"f\"\n"),
        "{ \"a\" : \"e \\\"f\\\"\\n\" ,\"c\":\"d\"}"
    );
    assert_eq!(set(r#"{"a": null}"#, &["a"], "b"), r#"{"a": "b"}"#);
    assert_eq!(
        set("{\n  \"a\": null\n}", &["a", "b"], "c"),
        "{\n  \"a\": {\n    \"b\": \"c\"\n  }\n}"
    );
    // As it was, however it is written.
    assert_eq!(set(r#"{"a": "\u0062"}"#, &["a"], "b"), r#"{"a": "\u0062"}"#);
    // The last of two counts.
    assert_eq!(
        set(r#"{"a": "b", "a": "b"}"#, &["a"], "c"),
        r#"{"a": "b", "a": "c"}"#
    );
}

#[test]
fn a_value_of_another_kind_is_left_alone() {
    let text = r#"{"a": "b", "c": {"d": "e"}, "f": [], "g": 1}"#;
    let mut json = Json::parse(text).expect("it is JSON");
    for path in [&["a", "b"][..], &["c"], &["f"], &["g"], &["g", "h"], &[]] {
        assert!(!json.set(path, "x"), "{path:?}");
    }
    assert_eq!(json.to_string(), text);
}

#[test]
fn a_new_name_is_written_as_its_neighbours_are() {
    for (text, written) in [
        ("{}\n", "{\n  \"x\": {\n    \"y\": \"z\"\n  }\n}\n"),
        (
            "{\r\n}\r\n",
            "{\r\n  \"x\": {\r\n    \"y\": \"z\"\r\n  }\r\n}\r\n",
        ),
        (
            "{\n\n\t\"b\" : 1,\n\n\t\"a\" : 2\n}",
            "{\n\n\t\"b\" : 1,\n\n\t\"a\" : 2,\n\t\"x\" : {\n\t\t\"y\" : \"z\"\n\t}\n}",
        ),
        (
            "{\r\n \"a\": 1\r\n}",
            "{\r\n \"a\": 1,\r\n \"x\": {\r\n  \"y\": \"z\"\r\n }\r\n}",
        ),
        ("{\n\"a\":1\n}", "{\n\"a\":1,\n\"x\":{\n\"y\":\"z\"\n}\n}"),
        (r#"{"a":1}"#, r#"{"a":1,"x":{"y":"z"}}"#),
        (r#"{ "a": 1, "x": {} }"#, r#"{ "a": 1, "x": { "y": "z" } }"#),
    ] {
        assert_eq!(set(text, &["x", "y"], "z"), written);
    }
}

#[test]
fn names_in_order_stay_in_order() {
    let text = "{\n  \"b\": 1,\n\n  \"d\": 2\n}";
    assert_eq!(
        set(text, &["c"], "x"),
        "{\n  \"b\": 1,\n  \"c\": \"x\",\n\n  \"d\": 2\n}"
    );
    assert_eq!(
        set(r#"{"b": 1, "d": 2}"#, &["a"], "x"),
        r#"{"a": "x", "b": 1, "d": 2}"#
    );
    assert_eq!(
        set(r#"{"b": 1, "d": 2}"#, &["e"], "x"),
        r#"{"b": 1, "d": 2, "e": "x"}"#
    );
    // One name is in no order yet.
    assert_eq!(set(r#"{"b":1}"#, &["a"], "x"), r#"{"b":1,"a":"x"}"#);
}

#[test]
fn a_file_known_to_be_sorted_is_kept_sorted() {
    let sorted = |text: &str, path: &[&str]| {
        let mut json = Json::parse(text).expect("it is JSON");
        json.keep_sorted();
        assert!(json.set(path, "x"));
        json.to_string()
    };
    assert_eq!(sorted(r#"{"b":1}"#, &["a"]), r#"{"a":"x","b":1}"#);
    assert_eq!(
        sorted(r#"{"b":{}}"#, &["b", "c", "e"]),
        r#"{"b":{"c":{"e":"x"}}}"#
    );
    assert_eq!(
        sorted(r#"{"b":{"c":1}}"#, &["b", "a"]),
        r#"{"b":{"a":"x","c":1}}"#
    );
    // Names that are in no order stay in theirs.
    assert_eq!(
        sorted(r#"{"c":1,"b":1}"#, &["a"]),
        r#"{"c":1,"b":1,"a":"x"}"#
    );
}

#[test]
fn what_the_file_escapes_is_escaped() {
    assert_eq!(
        set(r#"{"a":"\u00e9"}"#, &["é"], "/€😀"),
        r#"{"a":"\u00e9","\u00e9":"/\u20ac\ud83d\ude00"}"#
    );
    assert_eq!(
        set(r#"{"a":"\/","b":"\u00e9 é"}"#, &["c"], "é/"),
        r#"{"a":"\/","b":"\u00e9 é","c":"é\/"}"#
    );
    assert_eq!(set(r#"{"a":"b"}"#, &["c"], "é/"), r#"{"a":"b","c":"é/"}"#);
}

#[test]
fn what_is_taken_out_takes_its_comma_and_its_empty_objects() {
    let text = "{\n  \"a\": 1,\n\n  \"b\": {\"c\": {\"d\": 2, \"e\": 3}},\n  \"f\": {}\n}";
    assert_eq!(
        removed(text, &["a"]),
        "{\n  \"b\": {\"c\": {\"d\": 2, \"e\": 3}},\n  \"f\": {}\n}"
    );
    assert_eq!(
        removed(text, &["b", "c", "d"]),
        text.replace("\"d\": 2, ", "")
    );
    assert_eq!(
        removed(text, &["b", "c", "e"]),
        text.replace(", \"e\": 3", "")
    );
    assert_eq!(removed(text, &["f"]), text.replace(",\n  \"f\": {}", ""));
    assert_eq!(
        removed(r#"{"a": {"b": {"c": 1}}, "d": 2}"#, &["a", "b", "c"]),
        r#"{"d": 2}"#
    );
    assert_eq!(
        removed(r#"{"a": 1, "b": 2, "a": 3}"#, &["a"]),
        r#"{"b": 2}"#
    );
    // What is not there takes nothing with it.
    for path in [&["x"][..], &["f", "x"], &["a", "x"], &["b", "x"], &[]] {
        assert_eq!(removed(text, path), text, "{path:?}");
    }
}

#[test]
fn a_later_change_finds_what_an_earlier_one_made() {
    let mut json = Json::parse("{}").expect("it is JSON");
    assert!(json.set(&["a", "b"], "1"));
    assert!(json.set(&["a", "c"], "2"));
    json.remove(&["a", "b"]);
    assert_eq!(json.to_string(), "{\n  \"a\": {\n    \"c\": \"2\"\n  }\n}");
}
