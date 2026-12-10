//! What a config says, and what it says when it says nothing.

use reef_config::{
    Budget, Call, Callee, Check, Engine, Framework, IgnorePreset, Layer, Proposer, Provider, Role,
    Scan, Service, Severity, SignIn, Truth,
};
use reef_model::{CatalogFiles, ContextLevel, FormatId, State, Syntax};

use crate::{LEAST, config, locale};

const SPEC: &str = include_str!("../../../../SPEC.md");

fn human() -> Vec<Proposer> {
    vec![Proposer::Human]
}

fn engine(id: &str) -> Proposer {
    Proposer::Engine(id.to_owned())
}

#[test]
fn a_few_lines_are_a_project() {
    let config = config(LEAST);
    assert_eq!(config.project.source, locale("en"));
    assert_eq!(config.project.locales, [locale("nl"), locale("de")]);
    assert_eq!(
        config.project.catalogs,
        [CatalogFiles {
            format: FormatId::LaravelPhp,
            path: "lang/{locale}/*.php".to_owned(),
            source: None,
            syntax: Syntax::Plain,
            namespace: None,
            front_matter: vec![],
            states: None,
        }]
    );
    assert_eq!(config.project.roots, ["."]);
    assert_eq!((config.truth, config.layer), (Truth::Files, Layer::Actions));
    assert_eq!(config.frameworks, Framework::ALL);
    assert!(config.hardcoded.enabled);
    assert_eq!(config.scan, Scan::default());
    assert_eq!(config.scan.ignore_presets, IgnorePreset::ALL);
    assert!(config.scan.dynamic_presets);
    assert_eq!(config.context.default, ContextLevel::Code);
    assert_eq!(config.budget, None);
    assert_eq!(config.route.default, human());
    assert_eq!(config.glossary, ".reef/glossary.toml");
    assert_eq!(config.auth, [SignIn::Invite]);
    assert_eq!(
        config.checks.severity(Check::Plurals, &locale("nl")),
        Severity::Error
    );
    assert_eq!(
        config.checks.severity(Check::Unused, &locale("nl")),
        Severity::Warn
    );
}

#[test]
fn a_catalog_has_the_namespace_it_is_given() {
    let config = config(&format!(
        "{LEAST}[[catalog]]\nformat = \"laravel-php\"\n\
         path = \"Modules/DriftAlerts/lang/{{locale}}/*.php\"\nnamespace = \"drift-alerts\"\n"
    ));
    let namespaces = config
        .project
        .catalogs
        .iter()
        .map(|catalog| catalog.namespace.as_deref());
    assert_eq!(namespaces.collect::<Vec<_>>(), [None, Some("drift-alerts")]);
}

#[test]
fn the_example_of_the_spec_is_a_config() {
    let (_, example) = SPEC
        .split_once("### 4.2 `reef.toml`\n\n```toml\n")
        .expect("the example");
    let (example, _) = example.split_once("```").expect("its end");
    let config = config(example);
    let catalogs = &config.project.catalogs;
    assert_eq!(catalogs[1].namespace.as_deref(), Some("invoices"));
    assert_eq!(catalogs[2].syntax, Syntax::Icu);
    assert_eq!(config.project.roots, ["Modules", "app", "resources"]);
    assert_eq!(
        config.frameworks,
        [Framework::Laravel, Framework::Blade, Framework::VueI18n]
    );
    assert_eq!(config.hardcoded.ignore, ["**/DevMode/**"]);
    assert_eq!(
        config.context.get(&locale("uk")),
        &ContextLevel::Screenshots
    );
    assert_eq!(config.context.get(&locale("nl")), &ContextLevel::Code);
    assert_eq!(config.budget, Some(Budget { per_run: 400_000 }));
    assert_eq!(
        config.engines["claude"],
        Engine {
            service: Service::Llm {
                provider: Provider::Anthropic,
                model: "…".to_owned(),
            },
            variable: Some("ANTHROPIC_API_KEY".to_owned()),
        }
    );
    assert_eq!(config.route.get(&locale("fr")), &[engine("claude")]);
    assert_eq!(config.route.get(&locale("nl")), &human());
    assert_eq!(
        config.route.get(&locale("de")),
        &[engine("deepl"), engine("claude")]
    );
    assert_eq!(config.workflow.ship["production"], [State::new("approved")]);
    assert!((config.checks.max_ratio - 1.4).abs() < f64::EPSILON);
    assert_eq!(
        config.checks.severity(Check::Length, &locale("nl")),
        Severity::Warn
    );
    assert_eq!(config.auth.len(), 4);
}

#[test]
fn the_scan_is_set_beside_its_presets() {
    let config = config(&format!(
        r#"{LEAST}[scan]
frameworks = ["laravel", "i18next", "rust-i18n"]
ignore = ["**/DevMode/**"]
ignore_presets = ["vendor"]
dynamic = ["errors.*"]
dynamic_presets = false
mentions = false
[[scan.call]]
framework = "laravel"
name = "trans_db"
[[scan.call]]
framework = "i18next"
name = "<Translate id>"
[[scan.call]]
framework = "rust-i18n"
name = "tr!"
key = 1
"#
    ));
    let call = |framework, callee, key| Call {
        framework,
        callee,
        key,
    };
    assert_eq!(
        config.scan,
        Scan {
            ignore: vec!["**/DevMode/**".to_owned()],
            ignore_presets: vec![IgnorePreset::Vendor],
            dynamic: vec!["errors.*".to_owned()],
            dynamic_presets: false,
            mentions: false,
            calls: vec![
                call(
                    Framework::Laravel,
                    Callee::Function("trans_db".to_owned()),
                    0
                ),
                call(
                    Framework::I18next,
                    Callee::Element {
                        name: Some("Translate".to_owned()),
                        attribute: "id".to_owned()
                    },
                    0
                ),
                call(Framework::RustI18n, Callee::Macro("tr".to_owned()), 1),
            ],
        }
    );
}

#[test]
fn icu_is_the_syntax_of_the_formats_that_have_no_other() {
    for (format, syntax) in [
        ("icu-json", Syntax::Icu),
        ("arb", Syntax::Icu),
        ("po", Syntax::Plain),
    ] {
        let config = config(&LEAST.replace("laravel-php", format));
        assert_eq!(config.project.catalogs[0].syntax, syntax, "{format}");
    }
}

#[test]
fn a_string_catalog_needs_no_locale_in_its_path() {
    let text = LEAST
        .replace("laravel-php", "xcstrings")
        .replace("lang/{locale}/*.php", "App/*.xcstrings");
    assert_eq!(config(&text).project.catalogs[0].path, "App/*.xcstrings");
}

#[test]
fn a_document_is_laid_out_as_its_catalog_says() {
    let catalog = |format: &str, path: &str, more: &str| {
        let text = LEAST
            .replace("laravel-php", format)
            .replace("lang/{locale}/*.php", path);
        let config = config(&format!("{text}{more}"));
        let catalog = config.project.catalogs[0].clone();
        (catalog.path, catalog.source, catalog.front_matter)
    };
    let preset = [
        "title",
        "description",
        "summary",
        "sidebar_label",
        "linkTitle",
    ]
    .map(String::from);
    assert_eq!(
        catalog("markdown", "docs/**/*.md", "layout = \"directory\"\n"),
        (
            "docs/{locale}/**/*.md".to_owned(),
            Some("docs/**/*.md".to_owned()),
            preset.to_vec()
        )
    );
    assert_eq!(
        catalog("email", "*.mjml", "layout = \"directory\"\n").0,
        "{locale}/*.mjml"
    );
    assert_eq!(
        catalog("email", "mail/*.txt", "layout = \"suffix\"\n"),
        (
            "mail/*.{locale}.txt".to_owned(),
            Some("mail/*.txt".to_owned()),
            vec![]
        )
    );
    assert_eq!(
        catalog(
            "markdown",
            "docs/README",
            "layout = \"suffix\"\nsource = \"x.md\"\n"
        )
        .0,
        "docs/README.{locale}"
    );
    assert_eq!(
        catalog("markdown", "a.b/c", "layout = \"suffix\"\n").0,
        "a.b/c.{locale}"
    );
    assert_eq!(
        catalog(
            "markdown",
            "docs/{locale}/*.mdx",
            "front_matter = [\"title\", \"seo.title\"]\n"
        ),
        (
            "docs/{locale}/*.mdx".to_owned(),
            None,
            vec!["title".to_owned(), "seo.title".to_owned()]
        )
    );
}

#[test]
fn every_kind_of_engine_is_read() {
    let config = config(&format!(
        r#"{LEAST}
[[engine]]
id = "first"
kind = "llm"
provider = "openai"
model = "a"
secret = "KEY_1"
[[engine]]
id = "b"
kind = "llm"
provider = "mistral"
model = "a"
secret = "KEY"
[[engine]]
id = "c"
kind = "llm"
provider = "openai-compatible"
model = "a"
url = "http://localhost:11434"
[[engine]]
id = "d"
kind = "google"
secret = "KEY"
[[engine]]
id = "e"
kind = "azure"
secret = "KEY"
[[engine]]
id = "f"
kind = "deepl"
secret = "KEY"
[[engine]]
id = "g"
kind = "libretranslate"
url = "http://localhost:5000"
"#
    ));
    let url = |url: &str| url.to_owned();
    let llm = |provider| Service::Llm {
        provider,
        model: "a".to_owned(),
    };
    let services: Vec<&Service> = config
        .engines
        .values()
        .map(|engine| &engine.service)
        .collect();
    assert_eq!(
        services,
        [
            &llm(Provider::Mistral),
            &llm(Provider::OpenaiCompatible {
                url: url("http://localhost:11434")
            }),
            &Service::Google,
            &Service::Azure,
            &Service::Deepl,
            &llm(Provider::Openai),
            &Service::Libretranslate {
                url: url("http://localhost:5000")
            },
        ]
    );
    // Without a route, the first engine written translates.
    assert_eq!(config.route.default, [engine("first")]);
}

#[test]
fn a_check_is_set_for_every_locale_or_for_one() {
    let config = config(&format!(
        "{LEAST}[checks]\nmissing = \"off\"\nplurals = {{ locale = {{ nl = \"warn\" }} }}\nlength = {{ max_ratio = 2.0 }}\n"
    ));
    let severity = |check, tag| config.checks.severity(check, &locale(tag));
    assert_eq!(severity(Check::Missing, "nl"), Severity::Off);
    assert_eq!(severity(Check::Plurals, "nl"), Severity::Warn);
    assert_eq!(severity(Check::Plurals, "de"), Severity::Error);
    assert!((config.checks.max_ratio - 2.0).abs() < f64::EPSILON);
}

#[test]
fn every_check_has_the_name_it_is_set_by() {
    let names = [
        "missing",
        "unused",
        "orphans",
        "outdated",
        "placeholders",
        "markup",
        "syntax",
        "plurals",
        "glossary",
        "formality",
        "length",
        "hardcoded",
    ];
    let set = names.map(|name| format!("{name} = \"off\"")).join("\n");
    let config = config(&format!("{LEAST}[checks]\n{set}"));
    let read: Vec<&str> = config.checks.set.keys().map(|check| check.name()).collect();
    assert_eq!(read, names);
}

/// The workflow's states and transitions, written short.
fn workflow(written: &str) -> (Vec<String>, Vec<String>) {
    let workflow = config(&format!("{LEAST}{written}")).workflow;
    let transitions = workflow.transitions.iter().map(|way| {
        let role = match way.role {
            None => "anyone",
            Some(Role::Translator) => "translator",
            Some(Role::Reviewer) => "reviewer",
            Some(Role::Admin) => "admin",
        };
        format!("{} > {}: {role}", way.from, way.to)
    });
    (
        workflow.states.iter().map(ToString::to_string).collect(),
        transitions.collect(),
    )
}

#[test]
fn each_preset_is_a_whole_workflow() {
    let (states, ways) = workflow("[workflow]\npreset = \"simple\"\n");
    assert_eq!(states, ["missing", "outdated", "done"]);
    assert_eq!(ways, ["missing > done: anyone", "outdated > done: anyone"]);

    let first = [
        "missing > machine: anyone",
        "missing > reviewed: translator",
        "outdated > machine: anyone",
        "outdated > reviewed: translator",
        "machine > reviewed: reviewer",
    ];
    let (states, ways) = workflow("");
    assert_eq!(
        states,
        ["missing", "outdated", "machine", "reviewed", "approved"]
    );
    assert_eq!(ways[..5], first);
    assert_eq!(ways[5..], ["reviewed > approved: reviewer"]);

    let (states, ways) = workflow("[workflow]\npreset = \"strict\"\n");
    assert_eq!(
        states,
        [
            "missing",
            "outdated",
            "machine",
            "reviewed",
            "reviewed-twice",
            "approved"
        ]
    );
    assert_eq!(ways[..5], first);
    assert_eq!(
        ways[5..],
        [
            "reviewed > reviewed-twice: reviewer",
            "reviewed-twice > approved: reviewer"
        ]
    );
}

#[test]
fn a_project_adds_to_a_preset_or_has_its_own_workflow() {
    let own = r#"
[[workflow.state]]
id = "legal"
[[workflow.transition]]
from = "missing"
to = "legal"
role = "admin"
"#;
    assert_eq!(
        workflow(own),
        (
            ["missing", "outdated", "legal"].map(str::to_owned).to_vec(),
            vec!["missing > legal: admin".to_owned()]
        )
    );
    let (states, ways) = workflow(&format!("[workflow]\npreset = \"simple\"\n{own}"));
    assert_eq!(states, ["missing", "outdated", "done", "legal"]);
    assert_eq!(ways.len(), 3);
}

#[test]
fn a_transition_replaces_the_one_of_the_preset() {
    let (_, ways) = workflow(
        "[[workflow.transition]]\nfrom = \"reviewed\"\nto = \"approved\"\nrole = \"admin\"\n",
    );
    assert_eq!(ways.len(), 6);
    assert_eq!(ways[5], "reviewed > approved: admin");
}
