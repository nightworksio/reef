//! Matching usages with the keys of catalogs.

use reef_config::{Framework, Scan};
use reef_model::Key;
use reef_scan::{Index, Keys, Mention, Pattern, Settings, Written};

fn keys(keys: &[&str]) -> Keys {
    keys.iter().map(|key| Key::new(*key)).collect()
}

fn matching(keys: &Keys, target: &str) -> Vec<String> {
    let target = Pattern::parse(target);
    keys.matching(&target).map(ToString::to_string).collect()
}

#[test]
fn a_key_matches_itself_and_every_key_under_it() {
    let all = keys(&[
        "auth",
        "auth.failed",
        "auth.throttle",
        "authors.one",
        "errors.a.title",
        "x.title",
    ]);
    assert_eq!(
        matching(&all, "auth"),
        ["auth", "auth.failed", "auth.throttle"]
    );
    assert_eq!(matching(&all, "auth.failed"), ["auth.failed"]);
    assert_eq!(matching(&all, "errors.*.title"), ["errors.a.title"]);
    assert_eq!(matching(&all, "*.title"), ["errors.a.title", "x.title"]);
    assert_eq!(matching(&all, "none"), Vec::<String>::new());
    assert_eq!(all.iter().count(), 6);
}

/// A view that uses `text`, scanned with `scan`, and added to an index.
fn index(scan: &Scan, text: &str) -> Index {
    let settings = Settings::of(&[Framework::Laravel, Framework::Blade], scan);
    let mut index = Index::new(&settings);
    let found = reef_scan::scan(&settings, "app/A.php", text).unwrap();
    index.add("app/A.php", found);
    index
}

#[test]
fn what_a_framework_looks_up_itself_is_used_unless_the_presets_are_off() {
    let all = keys(&[
        "validation.required",
        "auth.failed",
        "auth.welcome",
        "errors.x",
    ]);
    let mut scan = Scan {
        dynamic: vec!["errors.*".to_owned()],
        ..Scan::default()
    };
    let unused = |index: &Index| -> Vec<String> {
        index.unused(&all).iter().map(ToString::to_string).collect()
    };
    let with = index(&scan, "<?php\n");
    assert_eq!(unused(&with), ["auth.welcome"]);
    assert_eq!(with.declared().len(), 12);
    scan.dynamic_presets = false;
    let without = index(&scan, "<?php\n");
    assert_eq!(
        unused(&without),
        ["auth.failed", "auth.welcome", "validation.required"]
    );
}

#[test]
fn a_text_with_the_shape_of_a_key_is_a_mention() {
    let text = "<?php\n\
        const KEY = 'core::days.';\n\
        $view = 'core::page';\n\
        $inside = 'core::help.hint';\n\
        $built = 'core::nav.' . $item;\n\
        $named = \"core::menu.{$item}\";\n\
        $tab = \"core::tab{$item}\";\n\
        $plain = 'a b.c';\n\
        $dot = '.title';\n\
        $none = 'title';\n\
        $double = 'a..b';\n";
    let scanned = index(&Scan::default(), text);
    let mentions: Vec<String> = (scanned.mentions().iter())
        .map(|mention| match &mention.key {
            Written::Literal(key) => key.clone(),
            written => format!("~{}", written.pattern()),
        })
        .collect();
    assert_eq!(
        mentions,
        [
            "~core::days.*",
            "core::page",
            "core::help.hint",
            "~core::nav.*",
            "~core::menu.*",
            "~core::tab*"
        ]
    );
    let all = keys(&[
        "core::days.mon",
        "core::page.title",
        "core::help.hint.more",
        "core::nav.home",
        "core::menu.x",
        "core::other",
    ]);
    let unused: Vec<String> = scanned
        .unused(&all)
        .iter()
        .map(ToString::to_string)
        .collect();
    // A view's name is no key with every key of a file under it.
    assert_eq!(unused, ["core::other", "core::page.title"]);
    assert_eq!(scanned.missing(&all), Vec::<&reef_scan::Usage>::new());

    let off = Scan {
        mentions: false,
        ..Scan::default()
    };
    let ignored = index(&off, text);
    assert_eq!(ignored.unused(&all).len(), 6);
}

#[test]
fn a_mention_covers_the_keys_it_may_be() {
    let file = "a.php".to_owned();
    let at = reef_scan::scan(
        &Settings::of(&[Framework::Laravel], &Scan::default()),
        "a.php",
        "<?php __('a.b');",
    )
    .unwrap()
    .usages[0]
        .at;
    let mention = |key: Written| Mention {
        file: file.clone(),
        at,
        key,
    };
    let inside = mention(Written::Literal("tax::page.reason".to_owned()));
    assert!(inside.covers("tax::page.reason"));
    assert!(inside.covers("tax::page.reason.large"));
    assert!(!inside.covers("tax::page.reasons"));
    let file_only = mention(Written::Literal("tax::page".to_owned()));
    assert!(file_only.covers("tax::page"));
    assert!(!file_only.covers("tax::page.title"));
    let pattern = mention(Written::Pattern(Pattern::parse("a.*")));
    assert!(pattern.covers("a.b"));
}

#[test]
fn a_problem_of_a_file_is_kept_with_it() {
    let broken = index(&Scan::default(), "<?php __('a.b'");
    assert_eq!(broken.problems()[0].file, "app/A.php");
    assert_eq!(broken.files(), 1);
}
