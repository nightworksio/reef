//! The `reef.toml` a project gets to start with.

use std::collections::BTreeMap;

use crate::config;

/// What `reef init` writes for these files, which must be a config. A file
/// given with a text holds it, and the others cannot be read.
fn init(files: &[(&str, &str)]) -> String {
    initialised(files).toml
}

/// What `reef init` makes of these files, as [`init`] does.
fn initialised(files: &[(&str, &str)]) -> reef_config::Init {
    let texts: BTreeMap<&str, &str> = files.iter().copied().collect();
    let names: Vec<String> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
    let read = |name: &str| {
        let asked = [
            "composer.json",
            "package.json",
            "Cargo.toml",
            ".xcstrings",
            "catalog.toml",
        ];
        assert!(
            asked.iter().any(|end| name.ends_with(end))
                || name.ends_with("ServiceProvider.php")
                || name.contains("/Providers/"),
            "{name} is not asked for"
        );
        texts
            .get(name)
            .filter(|text| !text.is_empty())
            .map(|text| (*text).to_owned())
    };
    let init = reef_config::init(&names, &read).expect("it is written");
    config(&init.toml);
    init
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
        ("lang/en/auth.php", ""),
        ("lang/vendor/courier/nl/mail.php", ""),
        ("lang/vendor/letters/en/mail.php", ""),
        ("lang/vendor/courier/LICENSE.php", ""),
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
path = "Modules/Sync/Resources/lang/{locale}/*.php"

[[catalog]]
format = "laravel-php"
path = "Modules/Tax/Resources/lang/{locale}/*.php"

[[catalog]]
format = "laravel-php"
path = "lang/vendor/*/{locale}/*.php"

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
fn a_lunarlight_crates_messages_are_told_by_the_file_beside_them() {
    let settings = "# What they are of.\nprefix = \"door\"\n";
    let (catalogs, locales) = found(&[
        ("crates/door/messages/catalog.toml", settings),
        ("crates/door/messages/en.toml", ""),
        ("crates/door/messages/nl.toml", ""),
        ("crates/lamp/messages/catalog.toml", settings),
        ("crates/lamp/messages/en.toml", ""),
        ("other/messages/catalog.toml", "name = \"x\"\n"),
        ("other/messages/en.toml", ""),
        ("crates/door/nl.toml", ""),
    ]);
    assert_eq!(catalogs, ["Lunarlight crates/*/messages/{locale}.toml"]);
    assert_eq!(locales, "en > nl");
}

#[test]
fn catalogs_by_their_extension() {
    let (catalogs, locales) = found(&[
        ("locale/nl/LC_MESSAGES/app.po", ""),
        ("locale/en/LC_MESSAGES/app.po", ""),
        ("po/de.po", ""),
        ("po/en.po", ""),
        ("src/locale/messages.fr.xlf", ""),
        ("src/locale/messages.en.xlf", ""),
        ("translations/messages.it.xliff", ""),
        ("translations/messages.en.xliff", ""),
        ("translations/validators.it.xliff", ""),
        ("translations/validators.en.xliff", ""),
        ("lib/l10n/app_pt_BR.arb", ""),
        ("lib/l10n/app_en.arb", ""),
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
        ("fastlane/metadata/android/en-US/title.txt", ""),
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
        ("site/content/en/blog/b.mdx", ""),
        ("README.md", ""),
        ("mail/nl/welcome.mjml", ""),
        ("mail/en/welcome.mjml", ""),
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
        ("website/blog/2024/a.md", ""),
        ("emails/welcome.nl.mjml", ""),
        ("emails/welcome.mjml", ""),
        ("other/sub/fr/x.md", ""),
        ("other/sub/en/x.md", ""),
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
    // Nor is it where Android's texts of no language are not there.
    assert_eq!(
        found(&[
            ("res/values-nl/strings.xml", ""),
            ("res/values-de/strings.xml", ""),
        ])
        .1,
        "de > nl"
    );
}

/// Each `[[catalog]]` that `reef init` writes for these files, with the
/// namespace it sets, and those whose namespace is guessed.
fn named(files: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
    let init = initialised(files);
    let catalogs = config(&init.toml).project.catalogs.into_iter();
    let catalogs = catalogs.map(|catalog| match catalog.namespace {
        Some(namespace) => format!("{} {namespace}", catalog.path),
        None => catalog.path,
    });
    let guessed = init.guessed.into_iter();
    let guessed = guessed.map(|(path, namespace)| format!("{path} {namespace}"));
    (catalogs.collect(), guessed.collect())
}

/// A provider that loads its module's catalogs with `code`, in a class with
/// these properties.
fn provider(properties: &str, code: &str) -> String {
    format!(
        "<?php\nnamespace App;\n\nclass ThisServiceProvider extends ServiceProvider\n{{\n\
         {properties}\n    public function boot(): void\n    {{\n        {code};\n    }}\n}}\n"
    )
}

#[test]
fn a_module_is_named_as_its_provider_registers_it() {
    let billing = provider(
        "",
        "$this->loadTranslationsFrom(__DIR__.'/../lang', 'billing')",
    );
    let alerts = provider(
        "",
        "$this->loadTranslationsFrom(dirname(__DIR__) . '/Resources/lang', 'drift-alerts')",
    );
    let files = [
        LARAVEL,
        (
            "Modules/Billing/Providers/BillingServiceProvider.php",
            &billing,
        ),
        ("Modules/Billing/lang/en/invoice.php", ""),
        ("Modules/Billing/lang/nl/invoice.php", ""),
        (
            "Modules/DriftAlerts/Providers/DriftAlertsServiceProvider.php",
            &alerts,
        ),
        ("Modules/DriftAlerts/Resources/lang/en/alert.php", ""),
    ];
    let (catalogs, guessed) = named(&files);
    assert_eq!(
        catalogs,
        [
            "Modules/Billing/lang/{locale}/*.php",
            "Modules/DriftAlerts/Resources/lang/{locale}/*.php drift-alerts",
        ]
    );
    assert_eq!(guessed, Vec::<String>::new());
    assert!(
        init(&files).contains("namespace = \"drift-alerts\""),
        "{}",
        init(&files)
    );
}

#[test]
fn only_a_modules_own_php_has_a_namespace_to_guess() {
    let files = [
        LARAVEL,
        ("Modules/Tax/Resources/lang/en.json", ""),
        ("lang/vendor/courier/en/mail.php", ""),
    ];
    let (catalogs, guessed) = named(&files);
    assert_eq!(
        catalogs,
        [
            "lang/vendor/*/{locale}/*.php",
            "Modules/Tax/Resources/lang/{locale}.json",
        ]
    );
    assert_eq!(guessed, Vec::<String>::new());
}

/// nwidart's provider, as `module:make` writes it now and as it did before.
const NWIDART: &str = "protected string $name = 'Blog';\n\
                       protected string $nameLower = 'blog';";
const NWIDART_LOAD: &str = "$this->loadTranslationsFrom(module_path($this->name, 'lang'), \
                            $this->nameLower)";

#[test]
fn nwidarts_modules_are_named_as_it_registers_them() {
    let blog = provider(NWIDART, NWIDART_LOAD);
    let shop = provider(
        &NWIDART.replace("Blog", "Shop").replace("blog", "shop"),
        NWIDART_LOAD,
    );
    let old = provider(
        "protected $moduleName = 'Legacy';\nprotected $moduleNameLower = 'legacy';",
        "$this->loadTranslationsFrom(module_path($this->moduleName, 'Resources/lang'), \
         $this->moduleNameLower)",
    );
    let files = [
        LARAVEL,
        (
            "Modules/Blog/app/Providers/BlogServiceProvider.php",
            blog.as_str(),
        ),
        ("Modules/Blog/lang/en/post.php", ""),
        ("Modules/Blog/lang/de/post.php", ""),
        ("Modules/Shop/app/Providers/ShopServiceProvider.php", &shop),
        ("Modules/Shop/lang/en/cart.php", ""),
        ("Modules/Legacy/Providers/LegacyServiceProvider.php", &old),
        ("Modules/Legacy/Resources/lang/en/page.php", ""),
    ];
    let (catalogs, guessed) = named(&files);
    assert_eq!(
        catalogs,
        [
            "Modules/*/lang/{locale}/*.php",
            "Modules/Legacy/Resources/lang/{locale}/*.php",
        ]
    );
    assert_eq!(guessed, Vec::<String>::new());
}

#[test]
fn a_namespace_a_helper_of_the_project_registers_is_a_guess() {
    // The helper is the project's own, and how it finds the directory is only
    // known when it runs.
    let helper = "<?php\ntrait LoadsModuleResources\n{\n    protected function load(string $namespace): void\n    \
                  {\n        $base = dirname(new ReflectionClass(static::class)->getFileName()).'/..';\n        \
                  $this->loadTranslationsFrom($base.'/Resources/lang', $namespace);\n    }\n}\n";
    let dev = provider("use LoadsModuleResources;", "$this->load('dev')");
    let files = [
        LARAVEL,
        ("Modules/Core/Providers/LoadsModuleResources.php", helper),
        ("Modules/DevMode/Providers/DevModeServiceProvider.php", &dev),
        ("Modules/DevMode/Resources/lang/en/console.php", ""),
        ("Modules/DevMode/Resources/lang/nl/console.php", ""),
        ("lang/en/auth.php", ""),
    ];
    let (catalogs, guessed) = named(&files);
    assert_eq!(
        catalogs,
        [
            "Modules/DevMode/Resources/lang/{locale}/*.php",
            "lang/{locale}/*.php",
        ]
    );
    assert_eq!(
        guessed,
        ["Modules/DevMode/Resources/lang/{locale}/*.php devmode"]
    );
}

#[test]
fn a_path_is_followed_as_far_as_the_code_says_it() {
    // Each module `M<n>` loads `Modules/M<n>/lang` as `n<n>`, or tries to.
    let cases: &[(&str, &str, bool)] = &[
        ("", "__DIR__.'/../lang', 'n0'", true),
        ("", "\\dirname(__DIR__) . \"/lang\", 'n1'", true),
        ("", "dirname(__DIR__, 2).'/M2/lang', 'n2'", true),
        ("", "module_path('M3', 'lang'), 'n3'", true),
        (
            "protected $name = 'M4';",
            "module_path($this->name).'/lang', 'n4'",
            true,
        ),
        ("", "base_path('Modules/M5/lang'), 'n5'", true),
        ("", "base_path() . '/Modules/M6/lang', 'n6'", true),
        ("", "realpath(__DIR__.'/../lang'), 'n7'", true),
        ("", "(__DIR__).('/../lang'), 'n8'", true),
        ("", "namespace: 'n9', path: __DIR__.'/../lang'", true),
        ("", "$base.'/lang', 'n10'", false),
        ("", "$this->missing.'/lang', 'n11'", false),
        (
            "protected $name;",
            "module_path($this->name).'/lang', 'n12'",
            false,
        ),
        ("", "unknown('Modules/M13/lang'), 'n13'", false),
        (
            "",
            "dirname('/var/www/Modules/M14/x').'/lang', 'n14'",
            false,
        ),
        ("", "dirname(__DIR__, 9).'/lang', 'n15'", false),
        ("", "dirname(__DIR__, $levels).'/lang', 'n16'", false),
        ("", "...$arguments", false),
        ("", "__DIR__.'/../../../../lang', 'n18'", false),
        ("", "$this->path(), 'n19'", false),
        // Without a namespace, Laravel adds the directory to its own.
        ("", "__DIR__.'/../lang'", false),
    ];
    let mut files = vec![LARAVEL];
    let texts: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(at, (properties, arguments, _))| {
            let load = format!("$this->loadTranslationsFrom({arguments})");
            (
                format!("Modules/M{at}/Providers/M{at}ServiceProvider.php"),
                provider(properties, &load),
                format!("Modules/M{at}/lang/en/a.php"),
            )
        })
        .collect();
    for (provider, text, catalog) in &texts {
        files.extend([(provider.as_str(), text.as_str()), (catalog.as_str(), "")]);
    }
    // Paths the app's own providers load, which no catalog is in.
    let app = provider(
        "",
        "$this->loadTranslationsFrom(resource_path('lang/x'), 'x');\n\
         $this->loadTranslationsFrom(lang_path('x'), 'x');\n\
         $this->loadTranslationsFrom(app_path('x'), 'x')",
    );
    files.push(("app/Providers/AppServiceProvider.php", &app));
    let (catalogs, guessed) = named(&files);
    for (at, (_, arguments, followed)) in cases.iter().enumerate() {
        let catalog = format!("Modules/M{at}/lang/{{locale}}/*.php");
        let expected = if *followed {
            format!("{catalog} n{at}")
        } else {
            catalog.clone()
        };
        assert!(catalogs.contains(&expected), "{arguments}: {catalogs:?}");
        let guess = format!("{catalog} m{at}");
        assert_eq!(
            guessed.contains(&guess),
            !followed,
            "{arguments}: {guessed:?}"
        );
    }
}

#[test]
fn a_module_s_catalogs_are_found_in_a_directory_of_any_case() {
    let (catalogs, _) = found(&[
        (
            "composer.json",
            "{\"require\": {\"laravel/framework\": \"^13\"}}",
        ),
        ("Modules/Tax/Lang/en/page.php", ""),
        ("Modules/Tax/Lang/nl/page.php", ""),
        ("Resources/Lang/nl.json", ""),
        ("Resources/Lang/en.json", ""),
        ("Lang/nl.json", ""),
        ("Lang/en.json", ""),
        ("web/Locales/nl.po", ""),
        ("web/Locales/en.po", ""),
    ]);
    assert_eq!(
        catalogs,
        [
            "LaravelPhp Modules/Tax/Lang/{locale}/*.php",
            "LaravelJson Lang/{locale}.json",
            "LaravelJson Resources/Lang/{locale}.json",
            "Po web/Locales/{locale}.po",
        ]
    );
}

#[test]
fn a_catalog_that_has_no_source_is_left_out_and_named() {
    let found = initialised(&[
        LARAVEL,
        ("Modules/Tax/lang/en/page.php", ""),
        ("Modules/Tax/lang/nl/page.php", ""),
        // The framework's own, whose English it keeps itself.
        ("lang/de/validation.php", ""),
        ("lang/nl/validation.php", ""),
        // A module of which nothing is known but that it is translated.
        ("Modules/Bank/lang/nl/page.php", ""),
        ("content/post.de.md", ""),
        ("po/nl.po", ""),
        ("fastlane/metadata/nl-NL/name.txt", ""),
        ("fastlane/metadata/android/en-US/title.txt", ""),
        ("app/src/main/res/values-nl/strings.xml", ""),
        ("App.xcstrings", ""),
    ]);
    let project = config(&found.toml).project;
    let paths = project.catalogs.iter().map(|files| files.path.as_str());
    let paths: Vec<&str> = paths.collect();
    assert_eq!(
        paths,
        [
            "Modules/Tax/lang/{locale}/*.php",
            "*.xcstrings",
            "fastlane/metadata/android/{locale}/*.txt",
        ]
    );
    assert_eq!(
        found.unsourced,
        [
            "Modules/Bank/lang/{locale}/*.php",
            "lang/{locale}/*.php",
            "po/{locale}.po",
            "app/src/main/res/values-{locale}/strings.xml",
            "content/*.{locale}.md",
            "fastlane/metadata/{locale}/*.txt",
        ]
    );
    // What is not written is not asked about.
    let guessed = [(
        "Modules/Tax/lang/{locale}/*.php".to_owned(),
        "tax".to_owned(),
    )];
    assert_eq!(found.guessed, guessed);
    assert_eq!(project.locales.len(), 2);
}

#[test]
fn a_source_that_is_kept_elsewhere_is_one() {
    let left_out = |files: &[(&str, &str)]| initialised(files).unsourced;
    assert_eq!(
        left_out(&[
            ("res/values/strings.xml", ""),
            ("res/values-nl/strings.xml", ""),
            ("content/post.md", ""),
            ("content/post.de.md", ""),
        ]),
        Vec::<String>::new()
    );
    // A String Catalog says the source language, and Android's texts of no
    // language are in that one, as a store's folder for a region may be.
    let catalog = |source: &str| format!(r#"{{"sourceLanguage":"{source}"}}"#);
    assert_eq!(
        left_out(&[
            ("App.xcstrings", &catalog("nl")),
            ("res/values/strings.xml", ""),
            ("res/values-de/strings.xml", ""),
            ("m/res/values-de/strings.xml", ""),
        ]),
        ["m/res/values-{locale}/strings.xml"]
    );
    assert_eq!(
        left_out(&[
            ("App.xcstrings", &catalog("en-US")),
            ("fastlane/metadata/en-US/name.txt", ""),
        ]),
        Vec::<String>::new()
    );
    // One of a language alone is no source of another's.
    assert_eq!(
        left_out(&[
            ("res/values-night/strings.xml", ""),
            ("res/values-nl/strings.xml", ""),
            ("m/res/values-en/strings.xml", ""),
        ]),
        ["res/values-{locale}/strings.xml"]
    );
    // One path of two is, where the other has its source.
    assert_eq!(
        left_out(&[
            ("a/locale/nl/x.po", ""),
            ("b/locale/en/x.po", ""),
            ("c/locale/de/x.po", ""),
        ]),
        Vec::<String>::new()
    );
}
