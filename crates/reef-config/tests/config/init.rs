//! The `reef.toml` a project gets to start with.

use std::collections::BTreeMap;

use crate::config;

/// What `reef init` writes for these files, which must be a config. A file
/// given with a text holds it, and the others cannot be read.
fn init(files: &[(&str, &str)]) -> String {
    let texts: BTreeMap<&str, &str> = files.iter().copied().collect();
    let names: Vec<String> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
    let read = |name: &str| {
        let asked = ["composer.json", "package.json", "Cargo.toml", ".xcstrings"];
        assert!(
            asked.iter().any(|end| name.ends_with(end)),
            "{name} is not asked for"
        );
        texts
            .get(name)
            .filter(|text| !text.is_empty())
            .map(|text| (*text).to_owned())
    };
    let text = reef_config::init(&names, &read).expect("it is written");
    config(&text);
    text
}

/// The catalogs and the languages, each catalog as its format and path.
fn found(files: &[(&str, &str)]) -> (Vec<String>, String) {
    let project = config(&init(files)).project;
    let catalogs = project.catalogs.iter().map(|catalog| {
        let source = catalog.source.as_ref().map(|source| format!(" ({source})"));
        format!(
            "{:?} {}{}",
            catalog.format,
            catalog.path,
            source.unwrap_or_default()
        )
    });
    let locales: Vec<&str> = project
        .locales
        .iter()
        .map(reef_model::Locale::as_str)
        .collect();
    (
        catalogs.collect(),
        format!("{} > {}", project.source, locales.join(" ")),
    )
}

const LARAVEL: (&str, &str) = (
    "composer.json",
    r#"{"require":{"laravel/framework":"^13.0"}}"#,
);
const VUE: (&str, &str) = ("package.json", r#"{"dependencies":{"vue-i18n":"11"}}"#);

#[test]
fn a_laravel_app_in_modules() {
    let text = init(&[
        LARAVEL,
        ("Modules/Tax/composer.json", "{}"),
        ("Modules/Tax/Resources/lang/en/page.php", ""),
        ("Modules/Tax/Resources/lang/nl/page.php", ""),
        ("Modules/Tax/Resources/lang/nl/help.php", ""),
        ("Modules/Sync/Resources/lang/en/page.php", ""),
        ("Modules/Sync/Resources/lang/.gitkeep", ""),
        ("Modules/Sync/Providers/SyncServiceProvider.php", ""),
        ("lang/pt_BR/auth.php", ""),
        ("app/Rules/Nl/Iban.php", ""),
        ("README", ""),
    ]);
    assert_eq!(
        text,
        r#"[project]
source = "en"
locales = ["nl", "pt-BR"]

[[catalog]]
format = "laravel-php"
path = "Modules/*/Resources/lang/{locale}/*.php"

[[catalog]]
format = "laravel-php"
path = "lang/{locale}/*.php"

[scan]
frameworks = ["laravel", "blade"]
"#
    );
}

#[test]
fn a_project_without_anything_to_translate() {
    assert_eq!(
        init(&[("src/main.c", "")]),
        "[project]\nsource = \"en\"\nlocales = []\n"
    );
}

#[test]
fn json_is_what_the_framework_reads() {
    let files = |manifest: (&'static str, &'static str)| {
        let files = [
            manifest,
            ("src/locales/en.json", ""),
            ("src/locales/nl.json", ""),
            ("data/nl.json", ""),
        ];
        found(&files).0
    };
    let package = |text| files(("package.json", text));
    assert_eq!(package(VUE.1), ["VueI18n src/locales/{locale}.json"]);
    assert_eq!(
        package(r#"{"@nuxtjs/i18n":""}"#),
        ["VueI18n src/locales/{locale}.json"]
    );
    assert_eq!(
        package(r#"{"i18next":""}"#),
        ["I18next src/locales/{locale}.json"]
    );
    assert_eq!(
        package(r#"{"next-intl":""}"#),
        ["IcuJson src/locales/{locale}.json"]
    );
    assert_eq!(package("{}"), Vec::<String>::new());
    assert_eq!(files(("composer.json", VUE.1)), Vec::<String>::new());
}

#[test]
fn laravels_own_json_beside_that_of_its_pages() {
    let (catalogs, _) = found(&[
        LARAVEL,
        VUE,
        ("lang/nl.json", ""),
        ("Modules/Tax/Resources/lang/nl.json", ""),
        ("resources/js/lang/nl.json", ""),
        ("resources/lang/nl/app.json", ""),
    ]);
    assert_eq!(
        catalogs,
        [
            "LaravelJson Modules/Tax/Resources/lang/{locale}.json",
            "LaravelJson lang/{locale}.json",
            "VueI18n resources/js/lang/{locale}.json",
            "VueI18n resources/lang/{locale}/*.json",
        ]
    );
    assert_eq!(
        found(&[VUE, ("lang/nl.json", "")]).0,
        ["VueI18n lang/{locale}.json"]
    );
}

#[test]
fn rust_is_told_by_its_manifest() {
    let text = init(&[
        ("a/Cargo.toml", "rust-i18n = \"3\""),
        ("b/Cargo.toml", "i18n-embed-fl = \"1\""),
    ]);
    assert!(
        text.ends_with("[scan]\nframeworks = [\"rust-i18n\", \"fluent\"]\n"),
        "{text}"
    );
}

#[test]
fn catalogs_by_their_extension() {
    let (catalogs, locales) = found(&[
        ("locale/nl/LC_MESSAGES/app.po", ""),
        ("po/de.po", ""),
        ("src/locale/messages.fr.xlf", ""),
        ("translations/messages.it.xliff", ""),
        ("translations/validators.it.xliff", ""),
        ("lib/l10n/app_pt_BR.arb", ""),
        ("lib/l10n/app.arb", ""),
        ("src/nl.po", ""),
        ("fastlane/metadata/en-US/title.txt", ""),
        ("fastlane/metadata/android/en-US/changelogs/1.txt", ""),
        ("docs/metadata/nl/title.txt", ""),
    ]);
    assert_eq!(
        catalogs,
        [
            "Po locale/{locale}/LC_MESSAGES/*.po",
            "Po po/{locale}.po",
            "Xliff src/locale/messages.{locale}.xlf",
            "Xliff translations/messages.{locale}.xliff",
            "Xliff translations/validators.{locale}.xliff",
            "Arb lib/l10n/app_{locale}.arb",
            "Fastlane fastlane/metadata/android/{locale}/changelogs/*.txt",
            "Fastlane fastlane/metadata/{locale}/*.txt",
        ]
    );
    assert_eq!(locales, "en > de fr it nl pt-BR");
}

#[test]
fn a_store_listing_is_in_the_languages_of_the_project() {
    let (catalogs, locales) = found(&[
        ("fastlane/metadata/en-US/name.txt", ""),
        ("fastlane/metadata/nl-NL/name.txt", ""),
        ("fastlane/metadata/zh-Hans/name.txt", ""),
        ("fastlane/metadata/review_information/notes.txt", ""),
        ("fastlane/metadata/default/name.txt", ""),
        ("fastlane/metadata/android/iw-IL/title.txt", ""),
        ("fastlane/metadata/android/fil/title.txt", ""),
    ]);
    assert_eq!(
        catalogs,
        [
            "Fastlane fastlane/metadata/android/{locale}/*.txt",
            "Fastlane fastlane/metadata/{locale}/*.txt",
        ]
    );
    assert_eq!(locales, "en > fil he nl zh-Hans");
}

#[test]
fn documents_in_a_directory_for_each_language() {
    let (catalogs, locales) = found(&[
        ("docs/en/index.md", ""),
        ("docs/nl/guide/start.md", ""),
        ("site/content/de/blog/a.mdx", ""),
        ("site/content/de/blog/b.mdx", ""),
        ("README.md", ""),
        ("mail/nl/welcome.mjml", ""),
    ]);
    assert_eq!(
        catalogs,
        [
            "Markdown docs/{locale}/**/*.md",
            "Markdown site/content/{locale}/**/*.mdx",
            "Email mail/{locale}/**/*.mjml",
        ]
    );
    assert_eq!(locales, "en > de nl");
}

#[test]
fn documents_beside_their_sources() {
    let (catalogs, locales) = found(&[
        ("docs/guide/start.md", ""),
        ("docs/nl/guide/start.md", ""),
        ("docs/zh/guide/start.md", ""),
        ("content/post.md", ""),
        ("content/post.de.md", ""),
        ("website/docs/intro.mdx", ""),
        (
            "website/i18n/fr/docusaurus-plugin-content-docs/current/intro.mdx",
            "",
        ),
        (
            "website/i18n/fr/docusaurus-plugin-content-blog/2024/a.md",
            "",
        ),
        ("emails/welcome.nl.mjml", ""),
        ("other/sub/fr/x.md", ""),
    ]);
    assert_eq!(
        catalogs,
        [
            "Markdown content/*.{locale}.md (content/*.md)",
            "Markdown docs/{locale}/**/*.md (docs/**/*.md)",
            "Markdown other/sub/{locale}/**/*.md",
            "Markdown website/i18n/{locale}/docusaurus-plugin-content-blog/**/*.md (website/blog/**/*.md)",
            "Markdown website/i18n/{locale}/docusaurus-plugin-content-docs/current/**/*.mdx (website/docs/**/*.mdx)",
            "Email emails/*.{locale}.mjml (emails/*.mjml)",
        ]
    );
    assert_eq!(locales, "en > de fr nl zh");
}

#[test]
fn androids_source_has_no_language() {
    let file = |directory: &str| format!("app/src/main/res/{directory}/strings.xml");
    let files: Vec<String> = [
        "values",
        "values-pt-rBR",
        "values-b+sr+Latn",
        "values-night",
        "raw",
    ]
    .map(file)
    .to_vec();
    let mut files: Vec<(&str, &str)> = files.iter().map(|name| (name.as_str(), "")).collect();
    files.extend([
        ("app/src/main/res/values/colors.xml", ""),
        ("app/src/main/res/values-de/colors.xml", ""),
        ("strings.xml", ""),
    ]);
    let (catalogs, locales) = found(&files);
    assert_eq!(
        catalogs,
        [
            "Android app/src/main/res/values-{locale}/strings.xml (app/src/main/res/values/strings.xml)"
        ]
    );
    assert_eq!(locales, "en > pt-BR sr-Latn");
}

#[test]
fn a_string_catalog_says_its_languages() {
    let catalog = r#"{"sourceLanguage":"nl","strings":{"a":{},"b":{"localizations":{"de":{},"zh-Hans":{}}}}}"#;
    let (catalogs, locales) = found(&[
        ("App/Localizable.xcstrings", catalog),
        ("App/InfoPlist.xcstrings", ""),
        ("Watch.xcstrings", "{"),
    ]);
    assert_eq!(
        catalogs,
        ["Xcstrings *.xcstrings", "Xcstrings App/*.xcstrings"]
    );
    assert_eq!(locales, "nl > de zh-Hans");
}

#[test]
fn without_english_the_first_language_is_the_source() {
    assert_eq!(
        found(&[("lang/nl/a.php", ""), ("lang/de/a.php", "")]).1,
        "de > nl"
    );
}
