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

/// The names `code` passes into the texts of the keys `known`, each key that
/// they are known of as `key: names`.
fn passed(name: &str, code: &str, scan: &Scan, known: &[&str]) -> Vec<String> {
    let frameworks = [Framework::Laravel, Framework::Blade, Framework::VueI18n];
    let settings = Settings::of(&frameworks, scan);
    let mut index = Index::new(&settings);
    index.add(name, reef_scan::scan(&settings, name, code).unwrap());
    let known = keys(known);
    let each = index.passed(&known).into_iter();
    let each = each.map(|(key, names)| {
        let names: Vec<&str> = names.into_iter().collect();
        format!("{key}: {}", names.join(" "))
    });
    each.collect()
}

#[test]
fn what_code_passes_is_known_where_all_of_it_is_written_out() {
    let of = |code: &str| {
        let code = format!("<?php {code}");
        passed("a.php", &code, &Scan::default(), &["a.b", "a.c"])
    };
    for (code, names) in [
        ("__('a.b');", ""),
        ("__('a.b', []);", ""),
        ("__('a.b', ['n' => $n, 'who' => $who->name]);", "n who"),
        ("__('a.b', ['n' => $n], 'nl');", "n"),
        ("trans('a.b', ['n' => 1]);", "n"),
        ("Lang::get('a.b', ['n' => 1]);", "n"),
        ("__('a.b', locale: 'nl', replace: ['n' => $n]);", "n"),
        ("trans_choice('a.b', $n);", "count"),
        ("trans_choice('a.b', $n, ['who' => $who]);", "count who"),
        ("trans_choice('a.b', $n, ['count' => 5]);", "count"),
        ("Lang::choice('a.b', $n, ['who' => $who]);", "count who"),
        // Those that pass any pass the same.
        (
            "__('a.b', ['n' => 1]); __('a.b'); __('a.b', ['n' => 2]);",
            "n",
        ),
        ("__('a.b'); __('a.b', ['n' => 1]);", "n"),
    ] {
        assert_eq!(of(code), [format!("a.b: {names}")], "{code}");
    }
    for code in [
        "__('a.b', $all);",
        "__('a.b', $all + ['n' => 1]);",
        "__('a.b', ['n' => 1, ...$more]);",
        "__('a.b', [$name => 1]);",
        "__('a.b', ['one']);",
        "__('a.b', ['n' => fn ($text) => $text]);",
        "__('a.b', ...$rest);",
        "__('a.b', replace: $all);",
        "trans_choice('a.b', $n, $all);",
        // One of two that is not known, or passes others.
        "__('a.b', ['n' => 1]); __('a.b', $all);",
        "__('a.b', $all); __('a.b', ['n' => 1]);",
        "__('a.b', ['n' => 1]); __('a.b', ['name' => 1]);",
        // The key is handed on somewhere.
        "__('a.b', ['n' => 1]); $keys = ['a.b'];",
        "__('a.b', ['n' => 1]); $key = 'a.' . $which;",
    ] {
        assert_eq!(of(code), Vec::<String>::new(), "{code}");
    }
    // Which key it is is not certain where it is built, and a group is no text.
    assert_eq!(of("__('a.' . $x, ['n' => 1]);"), Vec::<String>::new());
    assert_eq!(of("__('a', ['n' => 1]);"), Vec::<String>::new());
}

#[test]
fn what_code_passes_is_not_known_of_what_may_be_asked_for_otherwise() {
    let code = "<?php __('a.b', ['n' => 1]); tr('a.c', ['n' => 1]); __('Took :n', ['n' => 1]);";
    let known = ["a.b", "a.c", "Took :n"];
    let scan = |dynamic: &[&str]| Scan {
        dynamic: dynamic.iter().map(|&key| key.to_owned()).collect(),
        ..Scan::default()
    };
    // A helper that nothing says is one that hands its key on, and what a
    // helper does with what it is given is its own.
    let all = passed("a.php", code, &scan(&[]), &known);
    assert_eq!(all, ["Took :n: n", "a.b: n"]);
    let declared = passed("a.php", code, &scan(&["a.*"]), &known);
    assert_eq!(declared, ["Took :n: n"]);
    // A sentence has no shape to find it by where a call takes any key.
    let any = format!("{code} __($any, ['name' => 1]);");
    assert_eq!(passed("a.php", &any, &scan(&[]), &known), ["a.b: n"]);
    let texts = "<?php __('Save', ['n' => 1]); __('Took :n. Done', ['n' => 1]);";
    let known_texts = ["Save", "Took :n. Done"];
    assert_eq!(passed("a.php", texts, &scan(&[]), &known_texts).len(), 2);
    let any = format!("{texts} __($any);");
    let found = passed("a.php", &any, &scan(&[]), &known_texts);
    assert_eq!(found, Vec::<String>::new());
    let vue = "import { useI18n } from 'vue-i18n'\nconst { t } = useI18n()\nt('a.b', { n: 1 })";
    let found = passed("a.ts", vue, &scan(&[]), &known);
    assert_eq!(found, Vec::<String>::new());
    let blade = "<p>{{ __('a.b', ['n' => 1]) }} @choice('a.c', $n, ['who' => $who])</p>";
    let found = passed("resources/views/a.blade.php", blade, &scan(&[]), &known);
    assert_eq!(found, ["a.b: n", "a.c: count who"]);
}

/// The keys of `a.b`, `a.c` and `a.d` that `code` hands to a helper whose values
/// are not known, where `reef.toml` names `Copy::of` with its values at `values`.
fn handed(code: &str, values: Option<usize>) -> (Vec<String>, Vec<String>) {
    let scan = Scan {
        calls: vec![reef_config::Call {
            framework: Framework::Laravel,
            callee: "Copy::of".parse().unwrap(),
            key: 0,
            values,
        }],
        dynamic: vec!["a.d".to_owned()],
        ..Scan::default()
    };
    let code = format!("<?php {code}");
    let known = ["a.b", "a.c", "a.d"];
    let settings = Settings::of(&[Framework::Laravel], &scan);
    let mut index = Index::new(&settings);
    index.add("a.php", reef_scan::scan(&settings, "a.php", &code).unwrap());
    let keys = keys(&known);
    let handed = index.handed(&keys).into_iter();
    let handed = handed.map(ToString::to_string).collect();
    (passed("a.php", &code, &scan, &known), handed)
}

#[test]
fn what_a_helper_passes_is_known_where_reef_toml_says_which_argument_has_it() {
    let known = |code: &str, values: usize| {
        let (passed, handed) = handed(code, Some(values));
        assert_eq!(handed, Vec::<String>::new(), "{code}");
        passed
    };
    for (code, values, names) in [
        ("Copy::of('a.b', ['n' => $n]);", 1, "n"),
        ("Copy::of('a.b');", 1, ""),
        ("Copy::of('a.b', 5, ['n' => $n, 'who' => $w]);", 2, "n who"),
        // Another list is none of the values.
        ("Copy::of('a.b', ['class' => 'x'], ['n' => $n]);", 2, "n"),
        (
            "Copy::of('a.b', ['n' => $n]); __('a.b', ['n' => 1]);",
            1,
            "n",
        ),
    ] {
        assert_eq!(known(code, values), [format!("a.b: {names}")], "{code}");
    }
    for code in [
        "Copy::of('a.b', $all);",
        "Copy::of('a.b', [...$more]);",
        "Copy::of('a.b', ...$rest);",
        // By a name of the helper's own, which says nothing of its place.
        "Copy::of('a.b', with: ['n' => $n]);",
    ] {
        let unknown = (Vec::new(), vec!["a.b".to_owned()]);
        assert_eq!(handed(code, Some(1)), unknown, "{code}");
    }
}

#[test]
fn a_key_is_handed_on_where_a_helper_may_pass_what_nobody_knows() {
    let of = |code: &str| handed(code, None).1;
    for code in [
        "Copy::of('a.b', ['n' => $n]);",
        "Copy::of('a.b', ['n' => $n]); __('a.b', ['n' => $n]);",
        // One that `reef.toml` does not name.
        "Other::of('a.b', ['n' => $n]);",
        "$keys = ['a.b'];",
    ] {
        assert_eq!(of(code), ["a.b"], "{code}");
    }
    // What Laravel has itself is no helper, whatever it passes, nor is what
    // only asks. A key that is declared is not handed to anything.
    for code in [
        "__('a.b', $all); trans_choice('a.c', $n, $all);",
        "Lang::has('a.b'); Lang::hasForLocale('a.c', 'nl');",
        "$x = 1;",
    ] {
        assert_eq!(of(code), Vec::<String>::new(), "{code}");
    }
    let vue = "import { useI18n } from 'vue-i18n'\nconst { t } = useI18n()\nt('a.b', { n: 1 })";
    let settings = Settings::of(&[Framework::VueI18n], &Scan::default());
    let mut index = Index::new(&settings);
    index.add("a.ts", reef_scan::scan(&settings, "a.ts", vue).unwrap());
    assert!(index.handed(&keys(&["a.b"])).is_empty());
}
