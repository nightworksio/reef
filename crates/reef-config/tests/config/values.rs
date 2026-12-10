//! What a config says, and what it says when it says nothing.

use reef_config::{
    Budget, Check, ContextPreset, Engine, EngineContext, Framework, GlossaryUse, Layer, Limits,
    PerRequest, Proposer, Provider, Service, Settings, Severity, SignIn, Truth,
};
use reef_model::{CatalogFiles, ContextLevel, FormatId, Role, State, Syntax};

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
        }]
    );
    assert_eq!(config.project.roots, ["."]);
    assert_eq!((config.truth, config.layer), (Truth::Files, Layer::Actions));
    assert_eq!(config.frameworks, Framework::ALL);
    assert!(config.hardcoded.enabled);
    assert_eq!(config.context.levels.default, ContextLevel::Code);
    assert_eq!(config.context.limits, Limits::default());
    assert!(config.context.engines.is_empty());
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
fn the_example_of_the_spec_is_a_config() {
    let (_, example) = SPEC
        .split_once("### 4.2 `reef.toml`\n\n```toml\n")
        .expect("the example");
    let (example, _) = example.split_once("```").expect("its end");
    let config = config(example);
    assert_eq!(config.project.catalogs[1].syntax, Syntax::Icu);
    assert_eq!(config.project.roots, ["Modules", "app", "resources"]);
    assert_eq!(
        config.frameworks,
        [Framework::Laravel, Framework::Blade, Framework::VueI18n]
    );
    assert_eq!(config.hardcoded.ignore, ["**/DevMode/**"]);
    assert_eq!(
        config.context.levels.get(&locale("uk")),
        &ContextLevel::Screenshots
    );
    assert_eq!(
        config.context.levels.get(&locale("nl")),
        &ContextLevel::Code
    );
    assert_eq!(config.context.limits.preset, Some(ContextPreset::Standard));
    assert_eq!(
        config.context.engines["deepl"],
        EngineContext {
            level: Some(ContextLevel::Memory),
            limits: Limits {
                request: Some(PerRequest::Chars(2_000)),
                ..Limits::default()
            },
        }
    );
    assert_eq!(config.budget, Some(Budget { per_run: 400_000 }));
    let service = Service::Llm {
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5".to_owned(),
    };
    assert_eq!(
        config.engines["claude"],
        Engine {
            settings: Settings::preset(&service),
            service,
            variable: Some("ANTHROPIC_API_KEY".to_owned()),
        }
    );
    assert_eq!(config.route.get(&locale("fr")), &[engine("claude")]);
    assert_eq!(config.route.get(&locale("nl")), &human());
    assert_eq!(
        config.route.get(&locale("de")),
        &[
            Proposer::Memory,
            engine("deepl"),
            engine("claude"),
            Proposer::Human
        ]
    );
    assert_eq!(
        config.workflow.default.ship["production"],
        [State::new("approved")]
    );
    assert!((config.checks.max_ratio - 1.4).abs() < f64::EPSILON);
    assert_eq!(
        config.checks.severity(Check::Length, &locale("nl")),
        Severity::Warn
    );
    assert_eq!(config.auth.len(), 4);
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
project = "p"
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

/// An engine of each kind, as the preset leaves it and as `reef.toml` sets it.
const TUNED: &str = r#"
[[engine]]
id = "claude"
kind = "llm"
provider = "anthropic"
model = "a"
secret = "KEY"
[[engine]]
id = "deepl"
kind = "deepl"
secret = "KEY"
[[engine]]
id = "google"
kind = "google"
secret = "KEY"
project = "app-12"
[[engine]]
id = "tuned"
kind = "llm"
provider = "mistral"
model = "a"
secret = "KEY"
timeout = 300
max_tokens = 8000
batch = 1
[[engine]]
id = "glossaries"
kind = "deepl"
secret = "KEY"
glossary = "off"
[[engine]]
id = "fixed"
kind = "deepl"
secret = "KEY"
glossary = "1a2b"
[[engine]]
id = "kept"
kind = "deepl"
secret = "KEY"
glossary = "sync"
[[engine]]
id = "regional"
kind = "google"
secret = "KEY"
project = "app-12"
location = "us-central1"
glossary = "terms"
[[engine]]
id = "azure"
kind = "azure"
secret = "KEY"
region = "westeurope"
"#;

#[test]
fn an_engine_is_asked_as_its_preset_says_where_nothing_else_does() {
    let config = config(&format!("{LEAST}{TUNED}"));
    let settings = |id: &str| config.engines[id].settings.clone();
    let llm = Settings {
        timeout: 120,
        longest: 4_096,
        batch: 8,
        glossary: GlossaryUse::Off,
        project: None,
        location: "global".to_owned(),
        region: None,
    };
    assert_eq!(settings("claude"), llm);
    let mt = Settings {
        timeout: 30,
        ..llm.clone()
    };
    assert_eq!(
        settings("deepl"),
        Settings {
            glossary: GlossaryUse::Sync,
            ..mt.clone()
        }
    );
    assert_eq!(
        settings("google"),
        Settings {
            project: Some("app-12".to_owned()),
            ..mt.clone()
        }
    );
    assert_eq!(
        settings("tuned"),
        Settings {
            timeout: 300,
            longest: 8_000,
            batch: 1,
            ..llm
        }
    );
    assert_eq!(settings("glossaries").glossary, GlossaryUse::Off);
    assert_eq!(settings("kept").glossary, GlossaryUse::Sync);
    assert_eq!(
        settings("fixed").glossary,
        GlossaryUse::Named("1a2b".to_owned())
    );
    assert_eq!(
        settings("regional"),
        Settings {
            glossary: GlossaryUse::Named("terms".to_owned()),
            project: Some("app-12".to_owned()),
            location: "us-central1".to_owned(),
            ..mt.clone()
        }
    );
    assert_eq!(
        settings("azure"),
        Settings {
            region: Some("westeurope".to_owned()),
            ..mt
        }
    );
}

#[test]
fn the_memory_is_asked_first_where_a_route_says() {
    let config = config(&format!(
        "{LEAST}[[engine]]\nid = \"deepl\"\nkind = \"deepl\"\nsecret = \"KEY\"\n\
         [route]\ndefault = [\"tm-exact\", \"deepl\", \"human\"]\n"
    ));
    assert_eq!(
        config.route.default,
        [Proposer::Memory, engine("deepl"), Proposer::Human]
    );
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
    let workflow = config(&format!("{LEAST}{written}")).workflow.default;
    let transitions = workflow.transitions.iter().map(|way| {
        let role = way.role.as_ref().map_or("anyone", Role::as_str);
        let other = if way.someone_else {
            ", someone else"
        } else {
            ""
        };
        format!("{} > {}: {role}{other}", way.from, way.to)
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
            "reviewed > reviewed-twice: reviewer, someone else",
            "reviewed-twice > approved: reviewer, someone else"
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
[[workflow.transition]]
from = "outdated"
to = "legal"
role = "admin"
"#;
    assert_eq!(
        workflow(own),
        (
            ["missing", "outdated", "legal"].map(str::to_owned).to_vec(),
            ["missing > legal: admin", "outdated > legal: admin"]
                .map(str::to_owned)
                .to_vec()
        )
    );
    let (states, ways) = workflow(&format!("[workflow]\npreset = \"simple\"\n{own}"));
    assert_eq!(states, ["missing", "outdated", "done", "legal"]);
    assert_eq!(ways.len(), 4);
}

#[test]
fn a_transition_replaces_the_one_of_the_preset() {
    let (_, ways) = workflow(
        "[[workflow.transition]]\nfrom = \"reviewed\"\nto = \"approved\"\nrole = \"admin\"\n",
    );
    assert_eq!(ways.len(), 6);
    assert_eq!(ways[5], "reviewed > approved: admin");
}

#[test]
fn context_is_set_for_every_engine_and_for_one() {
    let config = config(&format!(
        "{LEAST}[[engine]]\nid = \"claude\"\nkind = \"llm\"\nprovider = \"anthropic\"\nmodel = \"m\"\nsecret = \"KEY\"\n\
         [context]\npreset = \"lean\"\nrequest = {{ tokens = 3_000 }}\nsuggestions = 2\nusages = 4\nlines = 5\nneighbours = 6\n\
         [context.engine.claude]\npreset = \"rich\"\nlevel = 2\nsuggestions = 1\nusages = 2\nlines = 3\nneighbours = 4\n"
    ));
    assert_eq!(
        config.context.limits,
        Limits {
            preset: Some(ContextPreset::Lean),
            request: Some(PerRequest::Tokens(3_000)),
            suggestions: Some(2),
            usages: Some(4),
            lines: Some(5),
            neighbours: Some(6),
        }
    );
    assert_eq!(
        config.context.engines["claude"],
        EngineContext {
            level: Some(ContextLevel::Code),
            limits: Limits {
                preset: Some(ContextPreset::Rich),
                request: None,
                suggestions: Some(1),
                usages: Some(2),
                lines: Some(3),
                neighbours: Some(4),
            },
        }
    );
    assert_eq!(ContextPreset::default(), ContextPreset::Standard);
}
