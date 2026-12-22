//! vue-i18n and i18next, in small projects.

use reef_config::Framework;
use reef_model::Key;
use reef_scan::Keys;

use crate::{fixture, usages};

const BOTH: [Framework; 2] = [Framework::VueI18n, Framework::I18next];

#[test]
fn every_way_vue_i18n_takes_a_key_is_found() {
    let index = fixture("vue", &BOTH);
    assert_eq!(
        usages(&index),
        [
            "src/components/Cart.vue:3:12 $t 'cart.title' [cart.title] High in Cart",
            "src/components/Cart.vue:4:5 <p v-t> 'cart.intro' [cart.intro] High in Cart",
            "src/components/Cart.vue:5:5 <p v-t> 'cart.object' [cart.object] High in Cart",
            "src/components/Cart.vue:6:5 <i18n-t keypath> 'cart.terms' [cart.terms] High in Cart",
            "src/components/Cart.vue:7:13 t 'cart.link' [cart.link] High in Cart",
            "src/components/Cart.vue:9:21 t ~cart.actions.* [cart.actions.*] Medium in Cart",
            "src/components/Cart.vue:9:53 $tc 'cart.items' [cart.items] High in Cart",
            "src/components/Cart.vue:11:16 t 'local.hello' [local.hello] High in Cart",
            "src/components/Cart.vue:20:15 te 'cart.label' [cart.label] High in Cart",
            "src/components/Cart.vue:20:34 t 'cart.label' [cart.label] High in Cart with name",
            "src/components/Legacy.vue:2:3 <i18n path> 'legacy.path' [legacy.path] High in Legacy",
            "src/components/Legacy.vue:9:14 this.$t 'legacy.method' [legacy.method] High in Legacy",
            "src/components/Legacy.vue:9:41 i18n.t 'legacy.global' [legacy.global] High in Legacy",
            "src/util.ts:2:10 t 'util.generic' [util.generic] Medium in format",
            "src/util.ts:2:30 i18n.t 'util.receiver' [util.receiver] High in format",
            "src/util.ts:2:56 other.t 'util.other' [util.other] Medium in format",
        ]
    );
    let problems: Vec<String> = (index.problems().iter())
        .map(|problem| {
            format!(
                "{}:{} {}: {}",
                problem.file, problem.at.position.line, problem.code, problem.message
            )
        })
        .collect();
    assert_eq!(
        problems,
        ["src/components/Legacy.vue:15 i18n-block: the messages are in yaml, which is not read"]
    );
    assert_eq!(index.files(), 3, "node_modules/ is passed over");
}

#[test]
fn a_components_own_messages_are_never_missing() {
    let index = fixture("vue", &BOTH);
    let keys: Keys = ["cart.title"].map(Key::new).into_iter().collect();
    let missing: Vec<String> = index
        .missing(&keys)
        .iter()
        .map(|usage| crate::short(usage))
        .collect();
    assert!(missing.iter().all(|usage| !usage.contains("local.hello")));
    assert!(missing.iter().any(|usage| usage.contains("cart.intro")));
}

#[test]
fn every_way_i18next_takes_a_key_is_found() {
    let index = fixture("react", &BOTH);
    assert_eq!(
        usages(&index),
        [
            "src/Profile.tsx:7:17 t 'title' [profile:page.title, common:page.title] High in Profile",
            "src/Profile.tsx:8:7 <Trans i18nKey> 'welcome' [profile:welcome] High in Profile",
            "src/Profile.tsx:9:8 t 'common:save' [common:save] High in Profile",
            "src/Profile.tsx:10:8 t ~status.* [profile:page.status.*, common:page.status.*] Medium in Profile",
            "src/Profile.tsx:11:8 t 'friend' [profile:page.friend, common:page.friend, profile:page.friend_*, common:page.friend_*] High in Profile with count",
            "src/Profile.tsx:12:8 t 'other' [extra:page.other] High in Profile",
            "src/Profile.tsx:13:8 t 'first' [profile:page.first, common:page.first] High in Profile",
            "src/Profile.tsx:13:8 t 'second' [profile:page.second, common:page.second] High in Profile",
            "src/Profile.tsx:19:10 i18next.t 'plain.key' [translation:plain.key, plain.key] High in Plain",
            "src/Profile.tsx:24:10 t 'label' [fixed:pre.label] High in label",
        ]
    );
}

#[test]
fn a_namespace_and_a_context_are_matched() {
    let index = fixture("react", &BOTH);
    let keys: Keys = [
        "profile:page.title",
        "profile:page.friend_male",
        "profile:welcome",
        "common:save",
        "common:page.status.active",
        "translation:plain.key",
        "fixed:pre.label",
        "extra:page.other",
        "common:page.second",
        "profile:unused",
    ]
    .map(Key::new)
    .into_iter()
    .collect();
    let unused: Vec<&str> = index.unused(&keys).iter().map(|key| key.as_str()).collect();
    assert_eq!(unused, ["profile:unused"]);
    let missing: Vec<String> = index
        .missing(&keys)
        .iter()
        .map(|usage| crate::short(usage))
        .collect();
    // `friend` is `friend_male` in the context it is given.
    assert_eq!(missing.len(), 1, "{missing:#?}");
    assert!(missing[0].contains("'first'"));
}

/// What a scan of `text`, at `path`, finds for `frameworks`, written short.
fn found(frameworks: &[Framework], path: &str, text: &str) -> (Vec<String>, Vec<String>) {
    let settings = reef_scan::Settings::of(frameworks, &reef_config::Scan::default());
    let scanned = reef_scan::scan(&settings, path, text).unwrap();
    let problems = scanned
        .problems
        .iter()
        .map(|problem| format!("{}: {}", problem.code, problem.message));
    (
        scanned.usages.iter().map(crate::short).collect(),
        problems.collect(),
    )
}

#[test]
fn a_key_may_follow_other_attributes_and_a_module_is_none() {
    let settings = reef_scan::Settings::of(&[Framework::VueI18n], &reef_config::Scan::default());
    let text = "<script setup>\nimport a from 'cart.utils';\n</script>\n\
                <template><p id=\"x\" v-t=\"'cart.title'\" /></template>";
    let scanned = reef_scan::scan(&settings, "src/A.vue", text).unwrap();
    let usages: Vec<String> = scanned.usages.iter().map(crate::short).collect();
    assert_eq!(
        usages,
        ["src/A.vue:4:11 <p v-t> 'cart.title' [cart.title] High in A"]
    );
    let mentions = scanned.mentions.iter();
    let mentions: Vec<String> = mentions
        .map(|mention| mention.key.pattern().to_string())
        .collect();
    assert_eq!(mentions, ["cart.title"]);
}

#[test]
fn a_file_is_read_for_the_framework_it_names() {
    let i18next = "import i18next from 'i18next';\ni18next.t('a');";
    let (usages, _) = found(&BOTH, "src/a.ts", i18next);
    assert_eq!(
        usages,
        ["src/a.ts:2:1 i18next.t 'a' [translation:a, a] High"]
    );
    let vue = "import { createI18n } from 'vue-i18n';\nt('a');";
    let (usages, _) = found(&[Framework::I18next, Framework::VueI18n], "src/a.ts", vue);
    assert_eq!(usages, ["src/a.ts:2:1 t 'a' [a] High"]);
    let nuxt = "import { useI18n } from '@nuxtjs/i18n';\nt('a');";
    let (usages, _) = found(&[Framework::I18next, Framework::VueI18n], "src/a.ts", nuxt);
    assert_eq!(usages, ["src/a.ts:2:1 t 'a' [a] High"]);
    let (usages, _) = found(&BOTH, "src/a.jsx", "t('a');");
    assert_eq!(usages, ["src/a.jsx:1:1 t 'a' [translation:a, a] Medium"]);
    let (usages, _) = found(
        &[Framework::I18next, Framework::VueI18n],
        "src/a.js",
        "t('a');",
    );
    assert_eq!(usages, ["src/a.js:1:1 t 'a' [translation:a, a] Medium"]);
    // A component of Vue, in a project that uses i18next alone.
    let (usages, problems) = found(
        &[Framework::I18next],
        "src/A.vue",
        "<template>{{ $t('a') }}</template>\n<i18n>{ nope }</i18n>",
    );
    assert_eq!(
        usages,
        ["src/A.vue:1:14 $t 'a' [translation:a, a] High in A"]
    );
    assert_eq!(
        problems,
        Vec::<String>::new(),
        "i18next has no blocks of its own"
    );
}

#[test]
fn setting_a_framework_up_says_a_file_uses_it() {
    let (usages, _) = found(&BOTH, "src/a.ts", "const { t } = useI18n();\nt('a');");
    assert_eq!(usages, ["src/a.ts:2:1 t 'a' [a] High"]);
}

#[test]
fn a_key_that_is_not_written_out() {
    let (usages, _) = found(
        &[Framework::VueI18n],
        "src/A.vue",
        "<template>\n<p v-t=\"key\" />\n<p v-t=\"{ args: 1 }\" />\n</template>\n<script>\n\
         t(); t(...rest); t(1); t(''); t(on ? 'a.b' : 'a.c'); t(on ? x : y); t(['a.d', x]); t(`${x}`);\n\
         </script>",
    );
    assert_eq!(
        usages,
        [
            "src/A.vue:2:1 <p v-t> ? [] Low in A",
            "src/A.vue:3:1 <p v-t> ? [] Low in A",
            "src/A.vue:6:31 t 'a.b' [a.b] Medium in A",
            "src/A.vue:6:31 t 'a.c' [a.c] Medium in A",
            "src/A.vue:6:54 t ? [] Low in A",
            "src/A.vue:6:69 t 'a.d' [a.d] Medium in A",
            "src/A.vue:6:69 t ? [] Low in A",
            "src/A.vue:6:84 t ? [] Low in A",
        ]
    );
}

#[test]
fn what_i18next_puts_before_a_key_is_found_where_it_is_set() {
    let (usages, _) = found(
        &[Framework::I18next],
        "src/a.tsx",
        "import { useTranslation, withTranslation, Trans } from 'react-i18next';\n\
         t('before');\n\
         function A() {\n\
           const { t } = useTranslation('one');\n\
           function B() {\n\
             const { t } = useTranslation('two', { other: 1 });\n\
             return t('inner');\n\
           }\n\
           return [t('outer'), t('x', { ns: ['a', 'b'] }), t(key), t('ns:k', { context: 'c' })];\n\
         }\n\
         withTranslation('three')(C);\n\
         t('after');\n\
         const f = getFixedT('en', 'four');\n\
         <Trans i18nKey='plain' />;",
    );
    assert_eq!(
        usages,
        [
            "src/a.tsx:2:1 t 'before' [translation:before, before] High",
            "src/a.tsx:7:8 t 'inner' [two:inner] High in B",
            "src/a.tsx:9:9 t 'outer' [one:outer] High in A",
            "src/a.tsx:9:21 t 'x' [a:x, b:x] High in A",
            "src/a.tsx:9:49 t ? [] Low in A",
            "src/a.tsx:9:57 t 'ns:k' [ns:k, ns:k_*] High in A",
            "src/a.tsx:12:1 t 'after' [three:after] High",
            "src/a.tsx:14:1 <Trans i18nKey> 'plain' [translation:plain, plain] High",
        ]
    );
}

#[test]
fn a_components_own_messages_are_read_where_they_are() {
    let component = "<!-- <i18n>{ \"x\": 1 }</i18n> -->\n\
        <template><template v-if=\"a\"><i18n path=\"t.path\" /></template></template>\n\
        <i18n/>\n\
        < notag\n\
        <i18n locale=\"en\">{ \"a\": { \"b\": \"B\" }, \"c\": \"C\" }</i18n>\n\
        <i18n src=\"./messages.json\"></i18n>\n\
        <i18n>[1, 2</i18n>\n\
        <i18n locale='en'>[\"x\"]</i18n>\n\
        <style>i18n {}</style>\n\
        <i18n lang=\"json5\">{ \"en\": { \"d\": \"D\" } }";
    let settings = reef_scan::Settings::of(&[Framework::VueI18n], &reef_config::Scan::default());
    let scanned = reef_scan::scan(&settings, "src/A.vue", component).unwrap();
    assert_eq!(scanned.local, ["a.b", "c", "d"]);
    let problems: Vec<String> = (scanned.problems.iter())
        .map(|problem| {
            format!(
                "{}:{} {}",
                problem.at.position.line, problem.code, problem.message
            )
        })
        .collect();
    assert_eq!(problems.len(), 3, "{problems:#?}");
    assert!(problems[0].starts_with("6:i18n-block the messages are in another file"));
    assert!(problems[1].starts_with("7:i18n-block EOF while parsing"));
    assert_eq!(
        problems[2], "10:syntax nothing closes this",
        "the facts say so"
    );
    assert_eq!(scanned.usages.len(), 1);

    let unclosed = "<template><p>{{ $t('a') }}</p>";
    let scanned = reef_scan::scan(&settings, "src/B.vue", unclosed).unwrap();
    assert_eq!(scanned.local, Vec::<String>::new());
    let opened = "<i18n";
    let scanned = reef_scan::scan(&settings, "src/C.vue", opened).unwrap();
    assert_eq!(scanned.local, Vec::<String>::new());
}

#[test]
fn options_that_are_no_object_say_nothing() {
    let (usages, _) = found(
        &[Framework::I18next],
        "src/a.ts",
        "useTranslation('n', options);\nt('a', options);",
    );
    assert_eq!(usages, ["src/a.ts:2:1 t 'a' [n:a] High"]);
}

#[test]
fn a_name_given_what_a_framework_set_up_is_followed() {
    let (usages, _) = found(
        &[Framework::I18next],
        "src/a.tsx",
        "import { useTranslation } from 'react-i18next';\n\
         function A() {\n\
           const { t } = useTranslation('one');\n\
           const { t: shared, i18n: other } = useTranslation('two', { keyPrefix: 'p' });\n\
           const [tr] = useTranslation('three');\n\
           const fixed = getFixedT('en', 'four');\n\
           other('x');\n\
           early('x');\n\
           const { t: early } = useTranslation('five');\n\
           const mine = format('x');\n\
           mine('x');\n\
           return [t('a'), shared('b'), tr('c'), fixed('d'), items.map((item) => shared(item))];\n\
         }\n\
         function B(shared) { const tr = shared; return [shared('x'), tr('x')]; }",
    );
    assert_eq!(
        usages,
        [
            "src/a.tsx:12:9 t 'a' [one:a] High in A",
            "src/a.tsx:12:17 shared 'b' [two:p.b] High in A",
            "src/a.tsx:12:30 tr 'c' [three:c] High in A",
            "src/a.tsx:12:39 fixed 'd' [four:d] High in A",
            "src/a.tsx:12:71 shared ? [] Low in A",
        ]
    );
    let (usages, _) = found(
        &[Framework::VueI18n],
        "src/A.vue",
        "<script setup>\nconst { t: label } = useI18n();\n</script>\n\
         <template>{{ label('a.b') }}</template>",
    );
    assert_eq!(usages, ["src/A.vue:4:14 label 'a.b' [a.b] High in A"]);
}

#[test]
fn a_key_that_is_one_of_several_may_be_built_too() {
    let (usages, _) = found(
        &[Framework::VueI18n],
        "src/a.ts",
        "import { useI18n } from 'vue-i18n';\n\
         t(a ? 'x.' + b : 'y.c');\nt(a ?? 'z');\nt(a && 'w.d');\nt('v.' + (a ? 'e' : 'f') + '.g');\n\
         t(a === 'not.a.key' && 'u.h');\nt(a && other('not.a.key'));\nt(a = 's.i');",
    );
    assert_eq!(
        usages,
        [
            "src/a.ts:2:1 t ~x.* [x.*] Medium",
            "src/a.ts:2:1 t 'y.c' [y.c] Medium",
            "src/a.ts:3:1 t 'z' [z] Medium",
            "src/a.ts:4:1 t 'w.d' [w.d] Medium",
            "src/a.ts:5:1 t ~v.*.g [v.*.g] Medium",
            "src/a.ts:6:1 t 'u.h' [u.h] Medium",
            "src/a.ts:7:1 t ? [] Low",
            "src/a.ts:8:1 t 's.i' [s.i] Medium",
        ]
    );
}

#[test]
fn what_is_taken_out_of_a_setup_otherwise_is_no_function_of_it() {
    // The second of the array is i18next's instance, and the first is `t`.
    let (usages, _) = found(
        &[Framework::I18next],
        "src/a.ts",
        "import { useTranslation } from 'react-i18next';\n\
         const [, other] = useTranslation('n');\nother('a');\n\
         const [label] = useTranslation('n');\nlabel('b');",
    );
    assert_eq!(usages, ["src/a.ts:5:1 label 'b' [n:b] High"]);
}

/// Looking through every name, or every setup, for each call would take the
/// square of these files' length, and longer than a test may.
#[test]
fn a_file_of_very_many_calls_is_read_in_one_go() {
    let count = 20_000;
    for (framework, piece, each) in [
        (
            Framework::VueI18n,
            "const { t } = useI18n(); t('a.b');\n",
            1,
        ),
        (
            Framework::I18next,
            "const { t } = useTranslation('n'); t('a.b');\n",
            1,
        ),
        (
            Framework::I18next,
            "useTranslation('n'); t(a && 'b.c');\n",
            1,
        ),
    ] {
        let settings = reef_scan::Settings::of(&[framework], &reef_config::Scan::default());
        let found = reef_scan::scan(&settings, "src/a.ts", &piece.repeat(count)).unwrap();
        assert_eq!(found.usages.len(), count * each, "{piece}");
    }
}
