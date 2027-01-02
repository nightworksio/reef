//! What a config says, and what it says when it says nothing.

use reef_config::{
    Budget, Call, Callee, Check, ContextPreset, Engine, EngineContext, Framework, GlossaryUse,
    Hardcoded, IgnorePreset, Layer, Limits, LoneWords, Per, PerRequest, Proposer, Provider, Scan,
    Service, Settings, Severity, Shows, SignIn, Truth,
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
            namespace: None,
            front_matter: vec![],
            states: None,
        }]
    );
    assert_eq!(config.project.roots, ["."]);
    assert_eq!((config.truth, config.layer), (Truth::Files, Layer::Actions));
    assert_eq!(config.frameworks, Framework::ALL);
    assert_eq!(config.hardcoded, Hardcoded::default());
    assert!(config.hardcoded.enabled && config.hardcoded.presets);
    assert_eq!(config.scan, Scan::default());
    assert_eq!(config.scan.ignore_presets, IgnorePreset::ALL);
    assert!(config.scan.dynamic_presets);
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
    assert_eq!(
        config.budget,
        Some(Budget {
            tokens: 400_000,
            per: Per::Run,
        })
    );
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
    assert_eq!(config.checks.min_source, 50);
    assert_eq!(
        config.checks.severity(Check::Length, &locale("nl")),
        Severity::Warn
    );
    assert_eq!(config.auth, [SignIn::MagicLink, SignIn::Invite]);
    assert_eq!(config.people["ada"].roles, [Role::new(Role::ADMIN)]);
}

#[test]
fn text_in_the_code_is_looked_for_beside_the_presets() {
    let config = config(&format!(
        r#"{LEAST}[scan.hardcoded]
ignore = ["a/**"]
presets = false
attributes = ["data-hint", "wire:confirm"]
ignore_elements = ["x-code"]
min_letters = 3
min_words = 0
min_letter_share = 100
lone_words = "any"
learn_names = false
[[scan.hardcoded.call]]
name = "Banner::show"
text = 1
[[scan.hardcoded.call]]
name = "*.notify"
"#
    ));
    let shows = |name: &str, text| Shows {
        callee: name.parse().unwrap(),
        text,
    };
    assert_eq!(
        config.hardcoded,
        Hardcoded {
            enabled: true,
            ignore: vec!["a/**".to_owned()],
            presets: false,
            attributes: ["data-hint", "wire:confirm"].map(str::to_owned).to_vec(),
            calls: vec![shows("Banner::show", 1), shows("*.notify", 0)],
            ignore_elements: vec!["x-code".to_owned()],
            min_letters: 3,
            min_words: 0,
            min_letter_share: 100,
            lone_words: LoneWords::Any,
            learn_names: false,
        }
    );
}

#[test]
fn text_in_the_code_is_looked_for_unless_the_scan_or_the_check_is_off() {
    let looks = |more: &str| config(&format!("{LEAST}{more}")).looks_for_text();
    assert!(looks(""));
    assert!(looks("[checks]\nhardcoded = \"error\"\n"));
    assert!(!looks("[checks]\nhardcoded = \"off\"\n"));
    assert!(!looks("[scan]\nhardcoded = { enabled = false }\n"));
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
values = 0
"#
    ));
    let call = |framework, callee, key, values| Call {
        framework,
        callee,
        key,
        values,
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
                    0,
                    None
                ),
                call(
                    Framework::I18next,
                    Callee::Element {
                        name: Some("Translate".to_owned()),
                        attribute: "id".to_owned()
                    },
                    0,
                    None
                ),
                call(
                    Framework::RustI18n,
                    Callee::Macro("tr".to_owned()),
                    1,
                    Some(0)
                ),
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
        ("lunarlight", Syntax::Mf2),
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
    // Only an engine of the project's own is where `reef.toml` says.
    let urls: Vec<&str> = services.iter().filter_map(|of| of.url()).collect();
    assert_eq!(urls, ["http://localhost:11434", "http://localhost:5000"]);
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
        "{LEAST}[checks]\nmissing = \"off\"\nplurals = {{ locale = {{ nl = \"warn\" }} }}\nlength = {{ max_ratio = 2.0, min_source = 8 }}\n"
    ));
    let severity = |check, tag| config.checks.severity(check, &locale(tag));
    assert_eq!(severity(Check::Missing, "nl"), Severity::Off);
    assert_eq!(severity(Check::Plurals, "nl"), Severity::Warn);
    assert_eq!(severity(Check::Plurals, "de"), Severity::Error);
    assert!((config.checks.max_ratio - 2.0).abs() < f64::EPSILON);
    assert_eq!(config.checks.min_source, 8);
}

#[test]
fn a_locale_has_its_own_settings_however_it_is_spelled() {
    let least = LEAST.replace("[\"nl\", \"de\"]", "[\"nl\", \"he\", \"pt-BR\"]");
    let config = config(&format!(
        "{least}[checks]\nplurals = {{ locale = {{ he = \"warn\", pt-BR = \"off\" }} }}\n\
         [workflow.locale.he]\npreset = \"strict\"\n"
    ));
    let severity = |tag| config.checks.severity(Check::Plurals, &locale(tag));
    // `iw` is `he` as it was once written, and case is not a difference.
    assert_eq!(severity("he"), Severity::Warn);
    assert_eq!(severity("iw"), Severity::Warn);
    assert_eq!(severity("PT-br"), Severity::Off);
    assert_eq!(severity("pt"), Severity::Error);
    let states = |tag| config.workflow.get(&locale(tag)).states.len();
    assert_eq!((states("iw"), states("he"), states("nl")), (6, 6, 5));
}

#[test]
fn every_check_has_the_name_it_is_set_by() {
    let names = [
        "missing",
        "unused",
        "unknown",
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

#[test]
fn the_store_and_publishing_have_presets_and_take_what_is_written() {
    use reef_config::{Author, Backend, Onto, Publish, Store};

    let config = config(LEAST);
    assert_eq!(config.store, Store::default());
    let presets = [Layer::Actions, Layer::Serverless, Layer::Container]
        .map(|layer| config.store.backend(layer));
    assert_eq!(presets, [Backend::Files, Backend::D1, Backend::Sqlite]);
    assert_eq!(config.publish, Publish::default());
    assert_eq!(config.publish.into, Onto::Pull);
    assert_eq!(config.publish.author, Author::Account);
    assert_eq!(config.publish.branch, "reef/translations");

    let config = super::config(&format!(
        "{LEAST}[store]\nbackend = \"durable-object\"\n\
         [publish]\ninto = \"commit\"\nbase = \"develop\"\ntitle = \"i18n\"\n\
         author = \"person\"\n"
    ));
    assert_eq!(
        config.store.backend(Layer::Container),
        Backend::DurableObject
    );
    assert_eq!(
        config.publish,
        Publish {
            into: Onto::Commit,
            branch: "reef/translations".to_owned(),
            base: Some("develop".to_owned()),
            title: "i18n".to_owned(),
            author: Author::Person,
        }
    );
}

#[test]
fn a_key_that_is_perhaps_unknown_is_no_more_serious_than_one_that_is() {
    let set = |more: &str| {
        let checks = config(&format!("{LEAST}{more}")).checks;
        (
            checks.severity(Check::Unknown, &locale("en")),
            checks.unsure,
        )
    };
    let (off, warn, error) = (Severity::Off, Severity::Warn, Severity::Error);
    for (more, expected) in [
        ("", (error, warn)),
        ("[checks]\nunknown = \"error\"\n", (error, warn)),
        ("[checks]\nunknown = \"warn\"\n", (warn, warn)),
        ("[checks]\nunknown = \"off\"\n", (off, off)),
        (
            "[checks]\nunknown = { unsure = \"error\" }\n",
            (error, error),
        ),
        ("[checks]\nunknown = { unsure = \"off\" }\n", (error, off)),
        (
            "[checks]\nunknown = { default = \"off\", unsure = \"warn\" }\n",
            (off, warn),
        ),
        ("[checks]\nmissing = \"off\"\n", (error, warn)),
    ] {
        assert_eq!(set(more), expected, "{more}");
    }
    let text = format!("{LEAST}[checks]\nunused = {{ unsure = \"warn\" }}\n");
    let errors = reef_config::read("reef.toml", &text).unwrap_err();
    assert_eq!(errors.mistakes[0].what, "`unused` has no `unsure`");
    assert_eq!(errors.mistakes[0].fix, "set it on `unknown`");
}

#[test]
fn a_config_says_where_each_catalog_is_written() {
    let text = format!("{LEAST}[[catalog]]\npath = \"po/{{locale}}.po\"\nformat = \"po\"\n");
    let config = reef_config::read("app/reef.toml", &text).unwrap();
    let at = |index: usize| config.catalog_at(index).to_string();
    assert_eq!(at(0), "app/reef.toml:6:1");
    assert_eq!(at(1), "app/reef.toml:8:1");
    assert_eq!(at(2), "app/reef.toml");
}

#[test]
fn a_budget_is_of_a_run_unless_it_says_otherwise() {
    let per = |written: &str| {
        let text = format!("[project]\nsource = \"en\"\n[context.budget]\ntokens = 9\n{written}");
        reef_config::read("reef.toml", &text)
            .unwrap()
            .budget
            .unwrap()
            .per
    };
    assert_eq!(per(""), Per::Run);
    assert_eq!(per("per = \"run\"\n"), Per::Run);
    assert_eq!(per("per = \"day\"\n"), Per::Day);
    assert_eq!(per("per = \"month\"\n"), Per::Month);
}
