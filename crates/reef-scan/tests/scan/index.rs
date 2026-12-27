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

/// The keys `code` asks for in vain of `known`, those that are certain first.
fn unknown(name: &str, code: &str, scan: &Scan, known: &[&str]) -> (Vec<String>, Vec<String>) {
    let frameworks = [Framework::Laravel, Framework::VueI18n, Framework::I18next];
    let settings = Settings::of(&frameworks, scan);
    let mut index = Index::new(&settings);
    index.add(name, reef_scan::scan(&settings, name, code).unwrap());
    let known = keys(known);
    let found = index.unknown(&known);
    let (sure, unsure): (Vec<_>, Vec<_>) = found.into_iter().partition(|one| one.sure);
    let named = |all: Vec<reef_scan::Unknown<'_>>| {
        let each = all.iter().map(|one| one.usage.key.pattern().to_string());
        each.collect()
    };
    (named(sure), named(unsure))
}

#[test]
fn a_key_no_catalog_has_is_unknown_and_certain_only_where_nothing_else_explains_it() {
    let code = "<?php
        __('auth.failed'); __('auth'); __('auth.typo'); __('nothing.here');
        __('tax::page.title'); __('tax::page.typo'); __('package::a.b');
        __('Save changes'); __('Dashboard');
        __('auth.' . $why); __('gone.' . $why); __($any);
        Lang::has('auth.asked'); Lang::hasForLocale('auth.asked', 'nl');
        __('validation.required'); __('pagination.next'); __('validation.' . $rule);
    ";
    let known = ["auth.failed", "tax::page.title"];
    let (sure, unsure) = unknown("a.php", code, &Scan::default(), &known);
    assert_eq!(sure, ["auth.typo", "nothing.here", "tax::page.typo"]);
    assert_eq!(
        unsure,
        ["package::a.b", "Save changes", "Dashboard", "gone.*"]
    );
    // What the project says is kept elsewhere is not looked for.
    let named = Scan {
        dynamic: vec![
            "package::*".to_owned(),
            "gone.a".to_owned(),
            "nothing.*".to_owned(),
        ],
        ..Scan::default()
    };
    let (sure, unsure) = unknown("a.php", code, &named, &known);
    assert_eq!(sure, ["auth.typo", "tax::page.typo"]);
    assert_eq!(unsure, ["Save changes", "Dashboard"]);
    // Nor is what the code builds, where either may be a part of the other.
    let built = "<?php __('a.b.' . $c); __('a.' . $c); __('b.' . $c);";
    let named = Scan {
        dynamic: vec!["a.b.*.d".to_owned()],
        ..Scan::default()
    };
    assert_eq!(unknown("a.php", built, &named, &known).1, ["b.*"]);
    let named = Scan {
        dynamic: vec!["a.*".to_owned()],
        ..Scan::default()
    };
    assert_eq!(unknown("a.php", built, &named, &known).1, ["b.*"]);
}

#[test]
fn a_call_that_may_be_another_s_is_never_certain() {
    let code = "import { useI18n } from 'vue-i18n'\nconst { t, te } = useI18n()\nt('a.typo'); te('a.asked'); t('a.b')";
    let (sure, unsure) = unknown("a.ts", code, &Scan::default(), &["a.b"]);
    assert_eq!((sure, unsure.len()), (vec!["a.typo".to_owned()], 0));
    let code = "import { useI18n } from 'vue-i18n'\nconst { t } = useI18n()\nt('a.one', 'One'); t('a.two', `Two ${n}`); t('a.three', { default: 'Three' }); t('a.four', { n: 1 }); t('a.five', 2)";
    let (sure, unsure) = unknown("a.ts", code, &Scan::default(), &["a.b"]);
    assert_eq!(sure, ["a.four", "a.five"]);
    assert_eq!(unsure, ["a.one", "a.two", "a.three"]);
    // What `<Trans>` holds is shown, and `<i18n-t>` has nothing to show.
    let code = "import { Trans } from 'react-i18next'\nexport const A = () => <Trans i18nKey=\"a.typo\">Hi</Trans>";
    let (sure, unsure) = unknown("a.tsx", code, &Scan::default(), &["a.b"]);
    assert_eq!((sure.len(), unsure), (0, vec!["a.typo".to_owned()]));
    let code = "<template><i18n-t keypath=\"a.typo\"></i18n-t></template>";
    let (sure, unsure) = unknown("a.vue", code, &Scan::default(), &["a.b"]);
    assert_eq!((sure, unsure.len()), (vec!["a.typo".to_owned()], 0));
    let (sure, unsure) = unknown("a.ts", "t('a.typo')", &Scan::default(), &["a.b"]);
    assert_eq!((sure.len(), unsure), (0, vec!["a.typo".to_owned()]));
}
