use serde_json::json;

use super::*;
use crate::testing::{files, now, reef};

#[test]
fn a_key_is_used_where_a_call_or_a_text_may_ask_for_it() {
    let code = "<?php\n__('auth.' . $why);\n__($any);\n$later = ['auth.failed', 'auth.wait'];\n__('auth.wait');\n";
    let files = files(&[
        ("app/More.php", code),
        ("app/Binary.php", "x"),
        ("app/Huge.php", "<?php __('auth.failed');"),
    ]);
    let path = Below::new("app/Binary.php").unwrap();
    now(files.write(&path, vec![0xff, 0xfe], lunarlight_files::Kept::SHARED)).unwrap();
    let reef = reef("", &files);
    let paths: Vec<String> = files
        .paths()
        .into_iter()
        .filter(|p| !p.contains("Huge"))
        .collect();
    let (index, texts) = now(reef.scanned(&paths));
    let read: Vec<&str> = texts.keys().map(String::as_str).collect();
    assert_eq!(read, ["app/Login.php", "app/More.php"]);
    let (places, count) = places(&index, &Key::new("auth.failed"));
    assert_eq!(count, 3);
    assert_eq!(
        places,
        [
            json!({ "path": "app/Login.php", "line": 3, "call": "__", "in": "login", "built": false }),
            json!({ "path": "app/More.php", "line": 2, "call": "__", "in": null, "built": true }),
            json!({ "path": "app/More.php", "line": 4, "call": null }),
        ]
    );
    let context = now(reef.context(&paths));
    let keys: Vec<&str> = context
        .usages
        .iter()
        .map(|usage| usage.key.as_str())
        .collect();
    assert_eq!(keys, ["auth.failed", "auth.wait"]);
    assert_eq!(context.files.len(), 2);
}

#[test]
fn no_more_than_twenty_places_are_named_and_all_are_counted() {
    let code = format!("<?php\n{}", "__('auth.failed');\n".repeat(23));
    let files = files(&[("app/More.php", &code)]);
    let (index, _) = now(reef("", &files).scanned(&files.paths()));
    let (places, count) = places(&index, &Key::new("auth.failed"));
    assert_eq!((places.len(), count), (20, 24));
}

#[test]
fn a_file_larger_than_anybody_writes_is_passed_over() {
    let of = |length: usize| {
        let start = "<?php __('auth.failed');";
        let code = format!("{start}{}", " ".repeat(length - start.len()));
        let files = files(&[("app/Login.php", &code)]);
        let (index, _) = now(reef("", &files).scanned(&files.paths()));
        index.usages().len()
    };
    assert_eq!(of(4 * 1024 * 1024), 1);
    assert_eq!(of(4 * 1024 * 1024 + 1), 0);
}

#[test]
fn a_scan_stops_where_whoever_runs_it_says() {
    let files = files(&[]);
    let reef = reef("", &files);
    let paths = files.paths();
    let mut scanning = std::pin::pin!(reef.scanned(&paths));
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(scanning.as_mut().poll(&mut context).is_pending());
}
