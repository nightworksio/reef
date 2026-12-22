//! Rust, with rust-i18n and Fluent.

use reef_config::Framework;

use crate::{fixture, usages};

#[test]
fn every_macro_that_takes_a_key_is_found() {
    let index = fixture("rust", &[Framework::RustI18n, Framework::Fluent]);
    assert_eq!(
        usages(&index),
        [
            "src/main.rs:7:9 t! 'app.title' [app.title] High in App::title with name",
            "src/main.rs:13:20 fl! 'hello-world' [hello-world] High in main",
            "src/main.rs:14:20 t! 'app.qualified' [app.qualified] High in main",
            "src/main.rs:15:20 tr! 'app.tr' [app.tr] High in main",
        ]
    );
}

#[test]
fn a_framework_the_project_does_not_use_finds_nothing() {
    let index = fixture("rust", &[Framework::Fluent]);
    let calls: Vec<&str> = index
        .usages()
        .iter()
        .map(|usage| usage.call.as_str())
        .collect();
    assert_eq!(calls, ["fl!"]);
    assert_eq!(fixture("rust", &[Framework::Laravel]).files(), 0);
}

#[test]
fn what_cannot_be_read_is_said() {
    let settings = reef_scan::Settings::of(&[Framework::RustI18n], &reef_config::Scan::default());
    let scanned = reef_scan::scan(&settings, "src/a.rs", "fn main() { t!(\"a\"").unwrap();
    assert_eq!(scanned.problems.len(), 1);
    assert_eq!(scanned.problems[0].file, "src/a.rs");
}
