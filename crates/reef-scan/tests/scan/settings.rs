//! What a scan reads, as `reef.toml` sets it.

use lunarlight_facts::script::Dialect;
use reef_scan::{Language, Pattern, Settings, Written};

const CONFIG: &str = r#"[project]
source = "en"
[scan]
frameworks = ["laravel", "blade", "vue-i18n"]
ignore = ["**/DevMode/**"]
ignore_presets = ["node-modules"]
"#;

#[test]
fn a_file_is_read_in_the_language_its_name_says() {
    for (path, language) in [
        ("resources/views/a.blade.php", Some(Language::Blade)),
        ("app/A.PHP", Some(Language::Php)),
        ("src/main.rs", Some(Language::Rust)),
        ("src/A.vue", Some(Language::Script(Dialect::Vue))),
        ("src/a.ts", Some(Language::Script(Dialect::TypeScript))),
        ("src/a.d.ts", None),
        ("README.md", None),
        ("Makefile", None),
    ] {
        assert_eq!(Language::of(path), language, "{path}");
    }
}

#[test]
fn what_reef_toml_ignores_is_not_read() {
    let config = reef_config::read("reef.toml", CONFIG).unwrap();
    let settings = Settings::new(&config);
    assert_eq!(settings.language("app/A.php"), Some(Language::Php));
    assert_eq!(settings.language("Modules/DevMode/A.php"), None);
    assert_eq!(
        settings.language("src/main.rs"),
        None,
        "the project uses no Rust"
    );
    assert_eq!(
        settings.language("vendor/a/A.php"),
        Some(Language::Php),
        "vendor is not ignored here"
    );
    assert!(settings.skips("web/node_modules"));
    assert!(settings.skips("Modules/DevMode"));
    assert!(!settings.skips("Modules/Tax"));
    assert!(settings.mentions());
    let laravel: Vec<String> = settings
        .declared()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(laravel.contains(&"validation.*".to_owned()));
}

#[test]
fn an_unknown_key_may_be_any() {
    assert_eq!(Written::Unknown.pattern(), Pattern::parse("*"));
    assert!(Written::Unknown.pattern().is_open());
}

#[test]
fn a_scan_reads_the_files_within_its_roots_that_nothing_passes_over() {
    let paths = [
        "app/A.php",
        "app/README.md",
        "application/A.php",
        "app/DevMode/A.php",
        "web/a.ts",
        "A.php",
    ]
    .map(str::to_owned);
    let read = |roots: &[&str]| -> Vec<String> {
        let mut config = reef_config::read("reef.toml", CONFIG).unwrap();
        config.project.roots = roots.iter().map(|root| (*root).to_owned()).collect();
        let settings = Settings::new(&config);
        let read = reef_scan::read_in(&config, &settings, &paths);
        read.cloned().collect()
    };
    assert_eq!(read(&["app"]), ["app/A.php"]);
    assert_eq!(read(&["./app/", "web"]), ["app/A.php", "web/a.ts"]);
    let all = ["app/A.php", "application/A.php", "web/a.ts", "A.php"];
    for root in [".", "", "./"] {
        assert_eq!(read(&[root]), all, "{root:?}");
    }
    assert_eq!(read(&[]), [""; 0]);
}
