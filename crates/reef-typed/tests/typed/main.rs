//! What `reef typed` writes for a project, read back by each language's own
//! grammar.

#![cfg(test)]

mod golden;
mod inert;
mod messages;
mod properties;

use std::collections::BTreeMap;

use reef_config::Config;
use reef_model::{Catalog, FormatId};
use reef_typed::{Messages, sources};

/// A project with a catalog of every format `reef typed` has a shape for.
pub(crate) const REEF_TOML: &str = r#"[project]
source = "en"
locales = ["nl"]

[[catalog]]
format = "vue-i18n"
path = "resources/js/locales/{locale}.json"

[[catalog]]
format = "i18next"
path = "public/locales/{locale}/*.json"

[[catalog]]
format = "i18next"
path = "src/locales/{locale}.json"

[[catalog]]
format = "icu-json"
path = "src/icu/{locale}.json"

[[catalog]]
format = "laravel-php"
path = "lang/{locale}/*.php"

[[catalog]]
format = "laravel-php"
path = "Modules/*/Resources/lang/{locale}/*.php"

[[catalog]]
format = "laravel-json"
path = "lang/{locale}.json"

[[catalog]]
format = "po"
path = "locale/{locale}/messages.po"

[[catalog]]
format = "android"
path = "res/values-{locale}/strings.xml"
source = "res/values/strings.xml"

[typed.ts]
[typed.php]
[typed.rust]
"#;

/// The project's files, by their paths.
pub(crate) const FILES: &[(&str, &str)] = &[
    (
        "resources/js/locales/en.json",
        r#"{
  "app": {
    "title": "Reef",
    "greeting": "Hello {name}, you have {0} new",
    "title.short": "R"
  },
  "app.title.long": "Reef, the translator",
  "cart": { "items": "no items | one item | {count} items" },
  "empty": "",
  "steps": ["One", "Two"],
  "link": "@:app.title"
}
"#,
    ),
    // A translation, which is not read.
    (
        "resources/js/locales/nl.json",
        r#"{ "app": { "title": "{" } }"#,
    ),
    (
        "public/locales/en/common.json",
        r#"{
  "save": "Save",
  "welcome": "Welcome, {{name}}! See $t(save).",
  "item_one": "{{count}} item",
  "item_other": "{{count}} items",
  "place_ordinal_one": "{{count}}st",
  "place_ordinal_other": "{{count}}th",
  "price": "{{amount, number}} on {{day, datetime}}",
  "broken": "{{unclosed"
}
"#,
    ),
    (
        "src/locales/en.json",
        r#"{ "nav": { "home": "Home \"sweet\" home */" } }"#,
    ),
    (
        "src/icu/en.json",
        r#"{
  "files": "{count, plural, one {# file} other {# files}}",
  "when": "{at, date, short}: {who}",
  "kind": "{gender, select, female {She} other {They}} said {said, number}",
  "odd": "{x} {x, number} {y, date} {y, number}",
  "bad": "{oops"
}
"#,
    ),
    (
        "lang/en/auth.php",
        "<?php\n\nreturn [\n    'failed' => 'These credentials do not match our records.',\n    \
         'throttle' => 'Too many attempts. Try again in :seconds seconds.',\n    \
         'apples' => '{0} No apples|[1,*] :count apples',\n    \
         'class' => 'A word PHP keeps',\n];\n",
    ),
    (
        "Modules/Tax/Resources/lang/en/page.php",
        "<?php\n\nreturn ['title' => 'Tax for :Name', 'rate' => 'Rate'];\n",
    ),
    (
        "lang/en.json",
        r#"{ "Welcome back, :name!": "Welcome back, :name!", "It's $5 */ ?> now": "It's $5 */ ?> now" }"#,
    ),
    (
        "locale/en/messages.po",
        "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
         #. Who is greeted.\nmsgid \"Hello %s\"\nmsgstr \"Hello %s\"\n",
    ),
    (
        "res/values/strings.xml",
        "<resources>\n    <string name=\"score\">%1$d points for %2$s at %3$tR</string>\n    \
         <plurals name=\"songs\">\n        <item quantity=\"one\">%d song</item>\n        \
         <item quantity=\"other\">%d songs</item>\n    </plurals>\n</resources>\n",
    ),
];

/// The project's config.
pub(crate) fn config() -> Config {
    reef_config::read("reef.toml", REEF_TOML).unwrap_or_else(|errors| panic!("{errors}"))
}

/// The source catalogs of `formats`.
pub(crate) fn catalogs(formats: &[FormatId]) -> Vec<(FormatId, Catalog)> {
    let files: BTreeMap<&str, &str> = FILES.iter().copied().collect();
    let paths: Vec<String> = files.keys().map(|path| (*path).to_owned()).collect();
    let read = |path: &str| {
        files
            .get(path)
            .map(|text| (*text).to_owned())
            .ok_or_else(|| "not there".to_owned())
    };
    sources(&config().project, formats, &paths, &read).unwrap_or_else(|error| panic!("{error}"))
}

/// The messages of the catalogs in `formats`.
pub(crate) fn messages(formats: &[FormatId]) -> Messages {
    let catalogs = catalogs(formats);
    Messages::of(catalogs.iter().map(|(format, catalog)| (*format, catalog)))
}
