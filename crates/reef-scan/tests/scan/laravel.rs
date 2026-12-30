//! Laravel's PHP and Blade, in a small project.

use reef_config::Framework;
use reef_model::Key;
use reef_scan::{Keys, Written};

use crate::{fixture, usages};

fn laravel() -> reef_scan::Index {
    fixture("laravel", &[Framework::Laravel, Framework::Blade])
}

#[test]
fn every_way_laravel_takes_a_key_is_found() {
    let index = laravel();
    assert_eq!(
        usages(&index),
        [
            "Modules/Tax/app/Report.php:5:12 __ 'tax::page.report' [tax::page.report] High in report",
            "Modules/Tax/resources/views/page.blade.php:1:8 __ 'tax::page.title' [tax::page.title] High in tax::page",
            "app/Http/Controllers/CheckoutController.php:11:18 __ 'checkout.title' [checkout.title] High in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:12:18 __ ~errors.* [errors.*] Medium in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:13:18 trans ~errors.*.detail [errors.*.detail] Medium in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:14:18 trans_choice 'checkout.items' [checkout.items] High in CheckoutController::store with count",
            "app/Http/Controllers/CheckoutController.php:15:18 Lang::has 'checkout.paid' [checkout.paid] High in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:15:47 Lang::get 'checkout.paid' [checkout.paid] High in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:16:19 __ 'checkout.many' [checkout.many] Medium in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:16:19 __ 'checkout.one' [checkout.one] Medium in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:17:21 __ 'Thank you for your order' [Thank you for your order] High in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:18:19 __ 'checkout.joined' [checkout.joined] High in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:19:20 __ ? [] Low in CheckoutController::store",
            "app/Http/Controllers/CheckoutController.php:24:16 Lang::choice 'checkout.lines' [checkout.lines] High in CheckoutController::store with count",
            "resources/views/checkout/summary.blade.php:2:8 __ 'checkout.title' [checkout.title] High in checkout.summary",
            "resources/views/checkout/summary.blade.php:3:8 __ 'checkout.intro' [checkout.intro] High in checkout.summary with name",
            "resources/views/checkout/summary.blade.php:4:4 @lang 'checkout.lang' [checkout.lang] High in checkout.summary",
            "resources/views/checkout/summary.blade.php:5:4 @choice 'checkout.items' [checkout.items] High in checkout.summary with count",
            "resources/views/checkout/summary.blade.php:8:19 __ 'checkout.section' [checkout.section] High in checkout.summary",
            "resources/views/checkout/summary.blade.php:10:12 __ ~checkout.steps.* [checkout.steps.*] Medium in checkout.summary",
            "resources/views/checkout/summary.blade.php:13:22 __ 'checkout.paid' [checkout.paid] High in checkout.summary",
            "resources/views/checkout/summary.blade.php:16:14 trans 'checkout.label' [checkout.label] High in checkout.summary",
            "resources/views/checkout/summary.blade.php:18:12 __ 'checkout.raw' [checkout.raw] High in checkout.summary",
        ]
    );
    assert_eq!(index.problems(), []);
    // vendor/ and storage/framework/ are passed over; the lang file is read.
    assert_eq!(index.files(), 5);
}

#[test]
fn a_comment_an_escape_and_verbatim_are_no_usages() {
    let index = laravel();
    let keys: Vec<String> = (index.usages().iter())
        .filter_map(|usage| match &usage.key {
            Written::Literal(key) => Some(key.clone()),
            _ => None,
        })
        .collect();
    for passed_over in [
        "checkout.commented",
        "checkout.hidden",
        "checkout.escaped",
        "checkout.verbatim",
        "vue.raw",
        "vendor.ignored",
        "compiled.ignored",
    ] {
        assert!(!keys.iter().any(|key| key == passed_over), "{passed_over}");
    }
}

#[test]
fn the_keys_of_the_catalogs_are_matched() {
    let index = laravel();
    let keys: Keys = [
        "checkout.title",
        "checkout.items",
        "checkout.unused",
        "errors.not_found",
        "errors.card.detail",
        "tax::page.title",
        "tax::page.report",
        "tax::page.footer",
        "validation.required",
        "auth.failed",
        "auth.welcome",
        "Thank you for your order",
    ]
    .map(Key::new)
    .into_iter()
    .collect();
    let unused: Vec<&str> = index.unused(&keys).iter().map(|key| key.as_str()).collect();
    assert_eq!(
        unused,
        ["auth.welcome", "checkout.unused", "tax::page.footer"]
    );
    let missing: Vec<String> = index
        .missing(&keys)
        .iter()
        .map(|usage| crate::short(usage))
        .collect();
    assert!(
        missing
            .iter()
            .all(|usage| !usage.contains("checkout.title"))
    );
    assert!(
        missing
            .iter()
            .any(|usage| usage.contains("'checkout.lang'"))
    );
    assert!(
        missing.iter().all(|usage| !usage.contains(" ? ")),
        "an unknown key is never missing"
    );
    assert!(
        missing.iter().all(|usage| !usage.contains("~errors")),
        "a pattern is never missing"
    );
    let pattern = &index.usages()[3];
    let found: Vec<&str> = index
        .found(&keys, pattern)
        .iter()
        .map(|key| key.as_str())
        .collect();
    assert_eq!(found, ["errors.card.detail", "errors.not_found"]);
}

#[test]
fn a_key_that_is_text_is_told_from_one_that_is_a_name() {
    let index = laravel();
    let text = |key: &str| {
        let usage = index
            .usages()
            .iter()
            .find(|usage| usage.key == Written::Literal(key.to_owned()));
        usage.unwrap().is_text()
    };
    assert!(text("Thank you for your order"));
    assert!(!text("checkout.title"));
    assert!(!text("tax::page.title"));
    let mut usage = index.usages()[0].clone();
    for (key, is_text) in [
        ("Dashboard", true),
        ("Hello.", true),
        (".hidden", true),
        ("tax::page", false),
        ("a.b-c_d", false),
        ("Save, then.go", true),
    ] {
        usage.key = Written::Literal(key.to_owned());
        assert_eq!(usage.is_text(), is_text, "{key}");
    }
    usage.key = Written::Unknown;
    assert!(!usage.is_text());
}

#[test]
fn a_usage_tells_a_translator_where_it_is() {
    let index = laravel();
    let usage = &index.usages()[3];
    let context = index.usages()[0].context().unwrap();
    assert_eq!(context.key, Key::new("tax::page.report"));
    assert_eq!(context.file, "Modules/Tax/app/Report.php");
    assert_eq!((context.line, context.call.as_str()), (5, "__"));
    assert_eq!(context.component.as_deref(), Some("report"));
    assert_eq!(
        usage.context(),
        None,
        "a usage of a key that is built tells no key"
    );
    assert!(usage.is_dynamic());
    assert!(!index.usages()[0].is_dynamic());
}

/// What a scan of the PHP `text` finds, written short, with what was not read.
fn php(text: &str, scan: &reef_config::Scan) -> (Vec<String>, usize) {
    let settings = reef_scan::Settings::of(&[Framework::Laravel], scan);
    let scanned = reef_scan::scan(&settings, "app/A.php", text).unwrap();
    (
        scanned.usages.iter().map(crate::short).collect(),
        scanned.problems.len(),
    )
}

#[test]
fn a_key_built_by_formatting_is_a_pattern() {
    let (usages, problems) = php(
        "<?php\n__(sprintf('a.%s.%%.%1$05d', $x));\n__(\\vsprintf('b.%s', [$x]));\n\
         __(sprintf($format, $x));\n__(strtolower('A'));\n__($a->sprintf('c.%s'));\n\
         __('d.' . \"e{$f}\");\n__(...$all);\n__(key: 'named.key');\n\
         __($reason === 'not_a_key' ? 'k.a' : 'k.b');",
        &reef_config::Scan::default(),
    );
    assert_eq!(
        usages,
        [
            "app/A.php:2:1 __ ~a.* [a.*] Medium",
            "app/A.php:3:1 __ ~b.* [b.*] Medium",
            "app/A.php:4:1 __ ? [] Low",
            "app/A.php:5:1 __ ? [] Low",
            "app/A.php:6:1 __ ? [] Low",
            "app/A.php:7:1 __ ~d.e* [d.e*] Medium",
            "app/A.php:9:1 __ 'named.key' [named.key] High",
            "app/A.php:10:1 __ 'k.a' [k.a] Medium",
            "app/A.php:10:1 __ 'k.b' [k.b] Medium",
        ]
    );
    assert_eq!(problems, 0);
}

#[test]
fn a_project_names_what_else_takes_a_key() {
    let scan = reef_config::Scan {
        calls: vec![
            reef_config::Call {
                framework: Framework::Laravel,
                callee: "$this->translator.get".parse().unwrap(),
                key: 0,
                values: None,
            },
            reef_config::Call {
                framework: Framework::Laravel,
                callee: "Copy::line".parse().unwrap(),
                key: 1,
                values: None,
            },
            reef_config::Call {
                framework: Framework::Blade,
                callee: "@t".parse().unwrap(),
                key: 0,
                values: None,
            },
        ],
        ..reef_config::Scan::default()
    };
    let (usages, _) = php(
        "<?php\ntrait T { function a() { $this->translator->get('a.b'); $other->get('a.c'); } }\n\
         \\App\\Copy::line($x, 'a.d'); Other::line($x, 'a.e'); Lang::get('a.f');",
        &scan,
    );
    assert_eq!(
        usages,
        [
            "app/A.php:2:26 translator.get 'a.b' [a.b] High in T::a",
            "app/A.php:3:1 Copy::line 'a.d' [a.d] High",
            "app/A.php:3:53 Lang::get 'a.f' [a.f] High",
        ]
    );
    assert_eq!(php("<?php __('a.b'", &scan).1, 1);
}

#[test]
fn a_usage_is_in_the_innermost_function_and_its_class() {
    let (usages, _) = php(
        "<?php\nclass A { function b() { return fn () => __('a.b'); } }\nenum E { case X; function l() { return __('a.c'); } }\n$f = function () { return __('a.d'); };",
        &reef_config::Scan::default(),
    );
    let components: Vec<&str> = usages
        .iter()
        .map(|usage| usage.rsplit(" in ").next().unwrap())
        .collect();
    assert_eq!(
        components,
        ["A::b", "E::l", "app/A.php:4:27 __ 'a.d' [a.d] High"]
    );
}
