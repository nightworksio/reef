use super::*;

fn rules(text: &str) -> Vec<(usize, Rule)> {
    scan("src/lib.rs", text)
        .findings
        .into_iter()
        .map(|finding| (finding.line, finding.rule))
        .collect()
}

#[test]
fn a_stub_breaks_nothing() {
    assert_eq!(rules("//! A crate.\n\n#![forbid(unsafe_code)]\n"), []);
}

#[test]
fn an_allow_is_a_suppression_wherever_it_is_written() {
    assert_eq!(rules("#![allow(dead_code)]\n"), [(1, Rule::Suppressed)]);
    assert_eq!(
        rules("\n#[allow(clippy::all)]\nfn a() {}\n"),
        [(2, Rule::Suppressed)]
    );
    assert_eq!(
        rules("mod a {\n    fn b() {\n        #[allow(unused)]\n        let c = 1;\n    }\n}\n"),
        [(3, Rule::Suppressed)]
    );
}

#[test]
fn an_expect_attribute_and_a_conditional_allow_are_suppressions_too() {
    assert_eq!(
        rules("#[expect(dead_code)]\nfn a() {}\n"),
        [(1, Rule::Suppressed)]
    );
    assert_eq!(
        rules("#[cfg_attr(feature = \"x\", allow(dead_code))]\nfn a() {}\n"),
        [(1, Rule::Suppressed)]
    );
    assert_eq!(
        rules("#[cfg_attr(a, cfg_attr(b, expect(dead_code)))]\nfn a() {}\n"),
        [(1, Rule::Suppressed)]
    );
}

#[test]
fn a_suppression_is_refused_in_test_code_as_well() {
    let text = "#[cfg(test)]\nmod tests {\n    #[allow(unused)]\n    fn a() {}\n}\n";
    assert_eq!(rules(text), [(3, Rule::Suppressed)]);
}

#[test]
fn other_attributes_and_the_word_in_prose_are_not_suppressions() {
    let text = "/// Never write #[allow(dead_code)] here.\n#[must_use]\n#[cfg_attr(test, derive(Clone))]\nfn a() -> &'static str { \"#[allow(x)]\" }\n";
    assert_eq!(rules(text), []);
}

#[test]
fn each_way_of_stopping_the_process_is_named() {
    let text = "fn a(b: Option<u8>) -> u8 {\n    b.unwrap();\n    b.expect(\"c\");\n    panic!(\"d\");\n    todo!()\n}\n";
    assert_eq!(
        rules(text),
        [
            (2, Rule::Stops),
            (3, Rule::Stops),
            (4, Rule::Stops),
            (5, Rule::Stops)
        ]
    );
}

#[test]
fn one_inside_a_macro_or_called_by_path_is_named() {
    assert_eq!(
        rules("fn a() { let b = vec![c.unwrap()]; }\n"),
        [(1, Rule::Stops)]
    );
    assert_eq!(
        rules("fn a() -> u8 { Option::unwrap(b) }\n"),
        [(1, Rule::Stops)]
    );
    assert_eq!(
        rules("fn a() { core::panic!(\"b\") }\n"),
        [(1, Rule::Stops)]
    );
}

#[test]
fn the_words_in_comments_strings_and_longer_names_are_not() {
    let text = "/// Does not unwrap(): see panic!().\n// todo!() later\nfn a(b: Option<u8>) -> u8 {\n    let c = \"x.unwrap() panic!()\";\n    std::panic::catch_unwind(|| ());\n    b.unwrap_or_default().max(b.unwrap_or(1))\n}\n";
    assert_eq!(rules(text), []);
}

#[test]
fn they_are_allowed_in_an_item_under_cfg_test() {
    let text = "fn a() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn b() {\n        Some(1).unwrap();\n        panic!(\"c\");\n    }\n}\n\n#[cfg(test)]\nfn fake() -> u8 { Some(1).expect(\"d\") }\n\n#[cfg(test)]\npub(crate) const E: u8 = Some(1).unwrap();\n";
    assert_eq!(rules(text), []);
}

#[test]
fn the_test_code_ends_where_its_item_ends() {
    let text = "#[cfg(test)]\nmod tests {\n    fn a() { Some(1).unwrap(); }\n}\n\nfn b() { Some(1).unwrap(); }\n";
    assert_eq!(rules(text), [(6, Rule::Stops)]);
    let text = "#[cfg(test)]\nuse a::{b, c};\nfn d() { panic!(\"e\") }\n";
    assert_eq!(rules(text), [(3, Rule::Stops)]);
}

#[test]
fn cfg_test_on_what_is_no_item_marks_no_test_code() {
    let text = "fn a(b: u8) -> u8 {\n    match b {\n        #[cfg(test)]\n        0 => c.unwrap(),\n        _ => d.unwrap(),\n    }\n}\n";
    assert_eq!(rules(text), [(4, Rule::Stops), (5, Rule::Stops)]);
}

#[test]
fn a_cfg_that_is_also_built_without_test_marks_no_test_code() {
    let text = "#[cfg(any(test, feature = \"fakes\"))]\nfn a() { Some(1).unwrap(); }\n";
    assert_eq!(rules(text), [(2, Rule::Stops)]);
    let text = "#[cfg(not(test))]\nfn a() { Some(1).unwrap(); }\n";
    assert_eq!(rules(text), [(2, Rule::Stops)]);
}

#[test]
fn a_file_that_opens_with_cfg_test_is_test_code() {
    let scan = scan("src/a.rs", "#![cfg(test)]\nfn a() { Some(1).unwrap(); }\n");
    assert_eq!(scan.findings, []);
    assert!(scan.wholly_test);
}

#[test]
fn a_declared_test_module_is_reported_and_an_ordinary_one_is_not() {
    let text = "mod a;\n#[cfg(test)]\nmod tests;\n#[cfg(test)]\npub(crate) mod fakes;\nmod b {\n    #[cfg(test)]\n    mod nested;\n}\n";
    let scan = scan("src/lib.rs", text);
    assert_eq!(scan.test_modules, ["tests", "fakes"]);
    assert!(!scan.wholly_test);
}

#[test]
fn a_declared_test_module_s_files_may_stop_the_process() {
    let stops = "fn a() { Some(1).unwrap(); }\n".to_owned();
    let files = [
        ("src/lib.rs".into(), "mod a;\n".to_owned()),
        ("src/a.rs".into(), "#[cfg(test)]\nmod tests;\n".to_owned()),
        ("src/a/tests.rs".into(), stops.clone()),
        ("src/a/tests/more.rs".into(), stops.clone()),
        ("src/a/other.rs".into(), stops.clone()),
        ("src/tests.rs".into(), stops),
    ];
    let found: Vec<String> = judge(&files, &|path| path.display().to_string())
        .into_iter()
        .map(|finding| finding.file)
        .collect();
    assert_eq!(found, ["src/a/other.rs", "src/tests.rs"]);
}

#[test]
fn a_test_file_still_may_not_suppress_or_hold_unsafe() {
    let files = [
        ("src/lib.rs".into(), "#[cfg(test)]\nmod tests;\n".to_owned()),
        (
            "src/tests.rs".into(),
            "#[allow(unused)]\nfn a() { unsafe { b() } }\n".to_owned(),
        ),
    ];
    let found: Vec<Rule> = judge(&files, &|path| path.display().to_string())
        .into_iter()
        .map(|finding| finding.rule)
        .collect();
    assert_eq!(found, [Rule::Suppressed, Rule::Unsafe]);
}

#[test]
fn unsafe_is_refused() {
    let text = "fn a() {\n    unsafe { b() }\n}\nunsafe fn c() {}\nunsafe impl Send for D {}\n";
    assert_eq!(
        rules(text),
        [(2, Rule::Unsafe), (4, Rule::Unsafe), (5, Rule::Unsafe)]
    );
    assert_eq!(
        rules("/// Holds no unsafe code.\nfn a() { let b = \"unsafe\"; }\n"),
        []
    );
}

#[test]
fn a_derive_over_a_credential_is_a_leak() {
    let text = "#[derive(Debug, Clone)]\npub struct Login {\n    pub user: String,\n    pub password: String,\n    api_key: Vec<u8>,\n    headers: HashMap<String, String>,\n}\n";
    assert_eq!(rules(text), [(4, Rule::Leak), (5, Rule::Leak)]);
    let text = "#[derive(serde::Serialize)]\nenum Auth {\n    None,\n    Bearer { access_token: String },\n    Basic { user: String, r#secret: Box<str> },\n}\n";
    assert_eq!(rules(text), [(4, Rule::Leak), (5, Rule::Leak)]);
    let text = "#[cfg_attr(feature = \"serde\", derive(Serialize))]\n#[non_exhaustive]\npub(crate) struct A<T> { client_secret: Option<T>, }\n";
    assert_eq!(rules(text), [(3, Rule::Leak)]);
}

#[test]
fn a_credential_in_a_redacting_type_is_not() {
    let text = "#[derive(Debug, Serialize)]\nstruct Login {\n    password: Secret<String>,\n    token: Option<SecretText>,\n    pairs: Vec<(String, lunarlight_secret::SecretText)>,\n    signing_keys: Vec<Secret<Vec<u8>>>,\n    key: String,\n    key_id: String,\n}\n";
    assert_eq!(rules(text), []);
}

#[test]
fn a_type_that_writes_its_own_debug_is_not_judged() {
    let text = "#[derive(Clone, PartialEq)]\nstruct Login { password: String }\n#[derive(Debug)]\nstruct Unit;\n#[derive(Debug)]\nstruct Pair(String, String);\n";
    assert_eq!(rules(text), []);
}

#[test]
fn a_file_that_is_not_rust_is_named_rather_than_passed() {
    assert_eq!(rules("fn a() { (\n"), [(1, Rule::Unreadable)]);
}

#[test]
fn a_crate_root_forbids_unsafe_only_with_the_inner_attribute() {
    assert!(forbids_unsafe("//! Doc.\n\n#![forbid(unsafe_code)]\n"));
    assert!(forbids_unsafe(
        "#![forbid(missing_docs, unsafe_code)]\nfn a() {}\n"
    ));
    assert!(!forbids_unsafe("//! #![forbid(unsafe_code)]\n"));
    assert!(!forbids_unsafe("#![deny(unsafe_code)]\n"));
    assert!(!forbids_unsafe("#[forbid(unsafe_code)]\nfn a() {}\n"));
    assert!(!forbids_unsafe("fn a() { (\n"));
}

#[test]
fn a_finding_reads_as_file_line_and_what_to_do() {
    let scan = scan("crates/a/src/lib.rs", "fn a() { b.unwrap(); }\n");
    assert_eq!(
        scan.findings.first().map(ToString::to_string).as_deref(),
        Some(
            "crates/a/src/lib.rs:1: `unwrap(` outside #[cfg(test)]; answer an error value instead"
        )
    );
}

#[test]
fn a_credential_is_looked_for_inside_the_type_that_wraps_it() {
    let bare = "#[derive(Debug)]\nstruct A {\n    token: Option<Vec<u8>>,\n}\n";
    assert_eq!(rules(bare), [(3, Rule::Leak)]);
    let held = "#[derive(Debug)]\nstruct A {\n    token: Option<Secret<Vec<u8>>>,\n}\n";
    assert_eq!(rules(held), []);
    let grouped = "#[derive(Debug)]\nstruct A {\n    token: (u8, SecretText),\n}\n";
    assert_eq!(rules(grouped), []);
    let literal = "#[derive(Debug)]\nstruct A {\n    token: [u8; 32],\n}\n";
    assert_eq!(rules(literal), [(3, Rule::Leak)]);
}

#[test]
fn a_crate_is_asked_for_the_workspace_s_lints_and_a_forbid_at_each_root() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.join("../..");
    let workspace = Workspace {
        root: root.clone(),
        packages: Vec::new(),
    };
    let kept = Package {
        directory: here.to_path_buf(),
        roots: vec![here.join("src/lib.rs"), here.join("src/main.rs")],
        ..Package::default()
    };
    assert_eq!(
        forbidding(&workspace, &kept).map_err(|error| error.to_string()),
        Ok(Vec::new())
    );
    // The root manifest sets the lints and so does not take them, and a
    // module is no crate root, so it carries no `forbid`.
    let loose = Package {
        directory: root.clone(),
        roots: vec![here.join("src/table.rs")],
        ..Package::default()
    };
    let found: Vec<(String, Rule)> = forbidding(&workspace, &loose)
        .expect("the manifest and the root are read")
        .into_iter()
        .map(|finding| (finding.what, finding.rule))
        .collect();
    assert_eq!(
        found,
        [
            (
                "does not take the workspace's lints; add `[lints]` with `workspace = true`"
                    .to_owned(),
                Rule::Unsafe
            ),
            (
                "is a crate root without `#![forbid(unsafe_code)]`".to_owned(),
                Rule::Unsafe
            ),
        ]
    );
}

#[test]
fn a_name_that_is_not_invoked_as_a_macro_stops_nothing() {
    assert_eq!(
        rules("fn a() {\n    let todo = (1, 2);\n    let panic = [todo];\n}\n"),
        []
    );
    assert_eq!(
        rules("fn a() {\n    panic!(\"b\");\n}\n"),
        [(2, Rule::Stops)]
    );
}

#[test]
fn only_cfg_test_itself_marks_test_code() {
    assert_eq!(
        rules("#[cfg(unix)]\nfn a() { Some(1).unwrap(); }\n"),
        [(2, Rule::Stops)]
    );
}

#[test]
fn an_item_the_file_ends_in_is_test_code_to_the_end_and_still_judged() {
    assert_eq!(
        rules("#[cfg(test)]\n#[allow(dead_code)]\nconst A: u8 = 1"),
        [(2, Rule::Suppressed)],
        "the item is read, although nothing ends it"
    );
    assert_eq!(
        rules("#[cfg(test)]\nconst A: u8 = Some(1).unwrap()"),
        [],
        "and all of it is test code"
    );
}

#[test]
fn only_a_module_declared_without_a_body_names_a_file_of_tests() {
    let modules = |text: &str| scan("src/lib.rs", text).test_modules;
    assert_eq!(modules("#[cfg(test)]\nmod tests;\n"), ["tests"]);
    assert_eq!(modules("#[cfg(test)]\npub(crate) mod fakes;\n"), ["fakes"]);
    assert_eq!(modules("#[cfg(test)]\nuse a;\n").len(), 0);
    assert_eq!(modules("#[cfg(test)]\nfn helper() {}\n").len(), 0);
    assert_eq!(modules("#[cfg(test)]\nmod inline {}\n").len(), 0);
}

#[test]
fn a_field_s_type_ends_at_the_comma_outside_its_angle_brackets() {
    let inside = "#[derive(Debug)]\nstruct A {\n    token: Map<u8, SecretText>,\n}\n";
    assert_eq!(rules(inside), [], "the comma is the type's own");
    let beside = "#[derive(Debug)]\nstruct A {\n    token: Vec<u8>,\n    other: SecretText,\n}\n";
    assert_eq!(
        rules(beside),
        [(3, Rule::Leak)],
        "the next field's type is not this field's"
    );
}
