//! What each layer serves, and what a config asks for that a layer cannot
//! serve (AGENTS.md, rule 5).

use std::collections::BTreeSet;

use lunarlight_doctor::{Report, Status};
use reef_config::{Feature, Layer};

use crate::{LEAST, config};

/// A config that asks for each feature, and the setting that asks, where
/// `reef doctor` places it.
const ASKING: [(Feature, &str, &str); 6] = [
    (
        Feature::Store,
        "[project]\nsource = \"en\"\nlocales = [\"nl\"]\ntruth = \"hybrid\"\n",
        "reef.toml:4:1 `project.truth`",
    ),
    (
        Feature::SignIn,
        "[project]\nsource = \"en\"\n[editor]\nauth = [\"magic-link\"]\n",
        "reef.toml:4:1 `editor.auth`",
    ),
    (
        Feature::Cloudflare,
        "[project]\nsource = \"en\"\n[store]\nbackend = \"durable-object\"\n",
        "reef.toml:4:1 `store.backend`",
    ),
    (
        Feature::Database,
        "[project]\nsource = \"en\"\n[store]\n backend = \"postgres\"\n",
        "reef.toml:4:2 `store.backend`",
    ),
    (
        Feature::Screenshots,
        "[project]\nsource = \"en\"\nlocales = [\"nl\", \"uk\"]\n[context.locale.uk]\n  level = 3\n",
        "reef.toml:5:3 `context.locale.uk.level`",
    ),
    (
        Feature::WorkersKv,
        "[project]\nsource = \"en\"\n[store]\nbackend = \"workers-kv\"\n",
        "reef.toml:4:1 `store.backend`",
    ),
];

/// Each finding of the layer's check, as its status, place and first
/// sentence.
fn found(text: &str, layer: Layer) -> Vec<String> {
    let mut report = Report::new("reef doctor");
    reef_config::served("reef.toml", text, &config(text), layer, &mut report);
    let lines = report.checks().iter().map(|checked| {
        assert_eq!((checked.id(), checked.title()), ("layer", "The layer"));
        let finding = checked.finding();
        let place = finding
            .location()
            .map(|place| format!("{place} "))
            .unwrap_or_default();
        format!("{} {place}{}", finding.status(), finding.what())
    });
    lines.collect()
}

fn everything(layer: Layer) -> Vec<String> {
    let name = layer.name();
    vec![format!(
        "ok the {name} layer serves everything reef.toml asks for"
    )]
}

#[test]
fn a_config_that_asks_for_nothing_more_is_served_everywhere() {
    for layer in Layer::ALL {
        assert_eq!(found(LEAST, layer), everything(layer));
    }
}

#[test]
fn a_feature_is_unserved_before_its_first_layer_and_served_from_it_on() {
    for (feature, text, setting) in ASKING {
        for layer in Layer::ALL {
            let expected = match feature.first() {
                None => vec![format!(
                    "fail {setting} asks for {}, which no layer serves",
                    feature.name()
                )],
                Some(first) if layer < first => vec![format!(
                    "fail {setting} asks for {}, which the {} layer cannot serve",
                    feature.name(),
                    layer.name()
                )],
                Some(_) => everything(layer),
            };
            assert_eq!(found(text, layer), expected, "{feature:?} on {layer:?}");
        }
    }
}

#[test]
fn a_budget_is_held_on_every_layer_but_a_worker() {
    let text = "[project]\nsource = \"en\"\n[context]\nbudget = { tokens = 9, per = \"run\" }\n";
    for layer in [Layer::Actions, Layer::Container] {
        assert_eq!(found(text, layer), everything(layer));
    }
    // It is no failure, as a Worker that has one serves everything else.
    assert_eq!(
        found(text, Layer::Serverless),
        [
            "warn reef.toml:4:1 `context.budget` is a budget no Worker can hold, so a Worker asks \
          no engine"
        ]
    );
}

#[test]
fn a_gap_says_why_and_names_the_first_layer_that_serves_it() {
    let (_, text, _) = ASKING[4];
    let mut report = Report::new("reef doctor");
    reef_config::served(
        "reef.toml",
        text,
        &config(text),
        Layer::Serverless,
        &mut report,
    );
    assert_eq!(report.status(), Status::Fail);
    let finding = report.checks()[0].finding();
    assert_eq!(
        finding.means(),
        Some("Screenshots are taken by Playwright, which runs in the container.")
    );
    assert_eq!(
        finding.todo(),
        Some(
            "run Reef on the container layer, the first that serves it, with `layer = \
             \"container\"` in `[project]`, or set the level to 2"
        )
    );
}

#[test]
fn a_refused_store_says_why_and_what_to_set_instead() {
    let (_, text, _) = ASKING[5];
    for layer in Layer::ALL {
        let mut report = Report::new("reef doctor");
        reef_config::served("reef.toml", text, &config(text), layer, &mut report);
        assert_eq!(report.status(), Status::Fail);
        assert_eq!(report.checks().len(), 1);
        let finding = report.checks()[0].finding();
        assert_eq!(
            finding.means(),
            Some(
                "Workers KV cannot compare and set, so two people's moves would overwrite each \
                 other unseen."
            )
        );
        assert_eq!(
            finding.todo(),
            Some("set `backend` in `[store]` to `d1` or `durable-object`")
        );
    }
}

#[test]
fn a_store_a_layer_cannot_reach_says_why_and_to_keep_the_layers_own() {
    let (_, text, _) = ASKING[3];
    let mut report = Report::new("reef doctor");
    reef_config::served(
        "reef.toml",
        text,
        &config(text),
        Layer::Serverless,
        &mut report,
    );
    let finding = report.checks()[0].finding();
    assert_eq!(
        finding.means(),
        Some(
            "A Worker reaches neither a SQLite file nor a Postgres server; the container keeps \
             its state in one."
        )
    );
    assert_eq!(
        finding.todo(),
        Some(
            "run Reef on the container layer, the first that serves it, with `layer = \
             \"container\"` in `[project]`, or remove `backend` from `[store]`, so that the \
             layer keeps its own store"
        )
    );
    let (_, text, _) = ASKING[2];
    let mut report = Report::new("reef doctor");
    reef_config::served(
        "reef.toml",
        text,
        &config(text),
        Layer::Actions,
        &mut report,
    );
    let finding = report.checks()[0].finding();
    assert_eq!(
        finding.means(),
        Some("D1 and Durable Objects are Cloudflare's, and only a Worker reaches them.")
    );
}

#[test]
fn a_store_is_asked_for_by_each_backend_but_the_files() {
    let asked = |backend: &str| {
        let text = format!("[project]\nsource = \"en\"\n[store]\nbackend = \"{backend}\"\n");
        let asked = reef_config::asked(&config(&text), &text);
        asked
            .into_iter()
            .map(|asked| (asked.feature, asked.setting, asked.line))
            .collect::<Vec<_>>()
    };
    let at = |feature| vec![(feature, "store.backend".to_owned(), 4)];
    assert_eq!(asked("d1"), at(Feature::Cloudflare));
    assert_eq!(asked("durable-object"), at(Feature::Cloudflare));
    assert_eq!(asked("sqlite"), at(Feature::Database));
    assert_eq!(asked("postgres"), at(Feature::Database));
    assert_eq!(asked("workers-kv"), at(Feature::WorkersKv));
    assert_eq!(asked("files"), Vec::new());
    let unset = "[project]\nsource = \"en\"\n[store]\n";
    assert_eq!(reef_config::asked(&config(unset), unset), Vec::new());
}

#[test]
fn every_gap_is_named_in_the_order_the_file_asks() {
    let text = "[project]\nsource = \"en\"\nlocales = [\"nl\", \"uk\"]\n\
                [editor]\nauth = [\"magic-link\"]\n\
                [context]\nlevel = 3\n\
                [context.locale.nl]\nlevel = 1\n\
                [context.locale.uk]\nlevel = 3\n";
    let found = found(text, Layer::Actions);
    let settings: Vec<&str> = found
        .iter()
        .filter_map(|line| line.split('`').nth(1))
        .collect();
    assert_eq!(settings, ["editor.auth", "context.locale.uk.level"]);
    let store = text.replace("[editor]", "truth = \"store\"\n[editor]");
    let asked = reef_config::asked(&config(&store), &store);
    let asked: Vec<(Feature, &str, u32)> = asked
        .iter()
        .map(|asked| (asked.feature, asked.setting.as_str(), asked.line))
        .collect();
    assert_eq!(
        asked,
        [
            (Feature::Store, "project.truth", 4),
            (Feature::SignIn, "editor.auth", 6),
            (Feature::Screenshots, "context.locale.uk.level", 12),
        ]
    );
}

#[test]
fn a_level_is_asked_for_where_some_locale_has_it() {
    let asked = |text: &str| {
        let asked = reef_config::asked(&config(text), text);
        asked
            .into_iter()
            .map(|asked| asked.setting)
            .collect::<Vec<_>>()
    };
    let project = "[project]\nsource = \"en\"\nlocales = [\"nl\", \"uk\"]\n";
    let default = format!("{project}[context]\nlevel = 3\n");
    assert_eq!(asked(&default), ["context.level"]);
    let one = format!("{default}[context.locale.nl]\nlevel = 2\n");
    assert_eq!(asked(&one), ["context.level"]);
    let both = format!("{one}[context.locale.uk]\nlevel = 0\n");
    assert_eq!(asked(&both), Vec::<String>::new());
    // An engine's level is the most it is told, and asks for nothing.
    let engine = format!(
        "{project}[[engine]]\nid = \"a\"\nkind = \"deepl\"\nsecret = \"KEY\"\n[context.engine.a]\nlevel = 3\n"
    );
    assert_eq!(asked(&engine), Vec::<String>::new());
    // A project with no locale but its source has nothing to show.
    let alone = "[project]\nsource = \"en\"\n[context]\nlevel = 3\n";
    assert_eq!(asked(alone), Vec::<String>::new());
}

#[test]
fn the_store_is_asked_for_in_both_its_truths() {
    let store = "[project]\nsource = \"en\"\ntruth = \"store\"\n";
    let asked = reef_config::asked(&config(store), store);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].feature, Feature::Store);
    assert_eq!((asked[0].line, asked[0].column), (3, 1));
}

#[test]
fn each_layer_serves_everything_the_one_before_it_does() {
    assert!(Layer::ALL.is_sorted());
    for pair in Layer::ALL.windows(2) {
        for feature in Feature::ALL {
            assert!(!pair[0].serves(feature) || pair[1].serves(feature));
        }
    }
    // Some layer serves each feature but one Reef refuses, and the actions
    // layer not all of them.
    for feature in Feature::ALL {
        let served = Layer::ALL.iter().any(|layer| layer.serves(feature));
        assert_eq!(served, feature.first().is_some(), "{feature:?}");
    }
    let refused: Vec<Feature> = Feature::ALL
        .into_iter()
        .filter(|feature| feature.first().is_none())
        .collect();
    assert_eq!(refused, [Feature::WorkersKv]);
    assert!(
        Feature::ALL
            .iter()
            .any(|feature| !Layer::Actions.serves(*feature))
    );
}

#[test]
fn a_layer_is_named_as_reef_toml_writes_it() {
    for layer in Layer::ALL {
        let text = format!("[project]\nsource = \"en\"\nlayer = \"{}\"\n", layer.name());
        assert_eq!(config(&text).layer, layer);
    }
}

#[test]
fn spec_holds_the_table_of_what_each_layer_serves() {
    let spec = include_str!("../../../../SPEC.md");
    let rows = Feature::ALL.map(|feature| {
        format!(
            "| {} | {} | {} |\n",
            feature.settings(),
            feature.name(),
            feature.first().map_or("none: it is refused", Layer::name)
        )
    });
    let table = format!(
        "| Setting | Asks for | First layer |\n|---|---|---|\n{}",
        rows.concat()
    );
    assert!(
        spec.contains(&table),
        "SPEC.md §3 lacks this table:\n{table}"
    );
}

/// The settings that may ask for a feature, and the feature each asks for.
const ASKS: [(&str, Feature); 12] = [
    ("project.truth", Feature::Store),
    ("editor.auth", Feature::SignIn),
    ("editor.people", Feature::SignIn),
    ("editor.github", Feature::SignIn),
    ("editor.gitlab", Feature::SignIn),
    ("editor.forgejo", Feature::SignIn),
    ("editor.oidc", Feature::OpenId),
    ("store.backend", Feature::Cloudflare),
    ("store.backend", Feature::Database),
    ("store.backend", Feature::WorkersKv),
    ("context.level", Feature::Screenshots),
    ("context.locale.<tag>.level", Feature::Screenshots),
];

/// Every other setting, which every layer serves. A table is named beside
/// what is in it.
const EVERY_LAYER: &[&str] = &[
    "project",
    "catalog",
    "scan",
    "context",
    "engine",
    "route",
    "workflow",
    "state",
    "checks",
    "glossary",
    "editor",
    "store",
    "publish",
    "screenshots",
    "screenshots.base_url",
    "screenshots.pages",
    "screenshots.steps",
    "screenshots.browser",
    "screenshots.viewport",
    "screenshots.margin",
    "screenshots.send",
    "project.source",
    "project.locales",
    "project.layer",
    "catalog.format",
    "catalog.path",
    "catalog.source",
    "catalog.syntax",
    "catalog.namespace",
    "catalog.layout",
    "catalog.front_matter",
    "scan.roots",
    "scan.frameworks",
    "scan.hardcoded",
    "scan.ignore",
    "scan.ignore_presets",
    "scan.dynamic",
    "scan.dynamic_presets",
    "scan.call",
    "scan.mentions",
    "scan.hardcoded.enabled",
    "scan.hardcoded.ignore",
    "scan.hardcoded.presets",
    "scan.hardcoded.attributes",
    "scan.hardcoded.call",
    "scan.hardcoded.call.name",
    "scan.hardcoded.call.text",
    "scan.hardcoded.ignore_elements",
    "scan.hardcoded.min_letters",
    "scan.hardcoded.min_words",
    "scan.hardcoded.min_letter_share",
    "scan.hardcoded.lone_words",
    "scan.hardcoded.learn_names",
    "scan.call.framework",
    "scan.call.name",
    "scan.call.key",
    "scan.call.values",
    "context.budget",
    "context.locale",
    "context.engine",
    "context.preset",
    "context.request",
    "context.suggestions",
    "context.usages",
    "context.lines",
    "context.neighbours",
    "context.budget.tokens",
    "context.budget.per",
    "context.request.tokens",
    "context.request.chars",
    "context.engine.<id>.level",
    "context.engine.<id>.preset",
    "context.engine.<id>.request",
    "context.engine.<id>.suggestions",
    "context.engine.<id>.usages",
    "context.engine.<id>.lines",
    "context.engine.<id>.neighbours",
    "engine.id",
    "engine.kind",
    "engine.provider",
    "engine.model",
    "engine.secret",
    "engine.url",
    "engine.timeout",
    "engine.max_tokens",
    "engine.batch",
    "engine.glossary",
    "engine.project",
    "engine.location",
    "engine.region",
    "workflow.preset",
    "workflow.machine",
    "workflow.source_changed",
    "workflow.untracked",
    "workflow.unknown_author",
    "workflow.open_to",
    "workflow.state",
    "workflow.transition",
    "workflow.role",
    "workflow.ship",
    "workflow.locale",
    "workflow.state.id",
    "workflow.transition.from",
    "workflow.transition.to",
    "workflow.transition.role",
    "workflow.transition.someone_else",
    "workflow.role.id",
    "workflow.role.includes",
    "state.dir",
    "state.authority",
    "checks.missing",
    "checks.unused",
    "checks.unknown",
    "checks.orphans",
    "checks.outdated",
    "checks.placeholders",
    "checks.markup",
    "checks.syntax",
    "checks.plurals",
    "checks.glossary",
    "checks.formality",
    "checks.length",
    "checks.hardcoded",
    "checks.<check>.default",
    "checks.<check>.locale",
    "checks.<check>.max_ratio",
    "checks.<check>.min_source",
    "checks.<check>.unsure",
    "glossary.file",
    "editor.idle_days",
    "editor.session_days",
    "editor.people.<id>.email",
    "editor.people.<id>.roles",
    "editor.people.<id>.locales",
    "editor.github.client_id",
    "editor.github.confirms_email",
    "editor.github.url",
    "editor.github.name",
    "editor.gitlab.client_id",
    "editor.gitlab.confirms_email",
    "editor.gitlab.url",
    "editor.gitlab.name",
    "editor.forgejo.client_id",
    "editor.forgejo.confirms_email",
    "editor.forgejo.url",
    "editor.forgejo.name",
    "editor.oidc.issuer",
    "editor.oidc.client_id",
    "editor.oidc.name",
    "typed",
    "typed.ts",
    "typed.php",
    "typed.rust",
    "typed.ts.out",
    "typed.ts.formats",
    "typed.ts.frameworks",
    "typed.ts.namespace",
    "typed.php.out",
    "typed.php.stub",
    "typed.php.class",
    "typed.php.formats",
    "typed.rust.out",
    "typed.rust.formats",
    "publish.into",
    "publish.branch",
    "publish.base",
    "publish.title",
    "mcp",
    "mcp.search",
    "mcp.show",
    "mcp.check",
    "mcp.add",
    "mcp.translate",
    "mcp.similar",
    "pseudo",
    "pseudo.locale",
    "pseudo.preset",
    "pseudo.accents",
    "pseudo.longer",
    "pseudo.brackets",
    "pseudo.formats",
];

/// The keys each table of `reef.toml` takes, as the reader names them when
/// it meets one it does not know: the table, and the text that puts an
/// unknown key in it.
const TABLES: &[(&str, &str)] = &[
    ("", "zzz = 1\n[project]\nsource = \"en\"\n"),
    ("project", "[project]\nsource = \"en\"\nzzz = 1\n"),
    ("catalog", "[[catalog]]\nzzz = 1\n"),
    ("scan", "[scan]\nzzz = 1\n"),
    ("scan.hardcoded", "[scan.hardcoded]\nzzz = 1\n"),
    ("scan.hardcoded.call", "[[scan.hardcoded.call]]\nzzz = 1\n"),
    ("scan.call", "[[scan.call]]\nzzz = 1\n"),
    ("context", "[context]\nzzz = 1\n"),
    ("context.budget", "[context.budget]\nzzz = 1\n"),
    ("context.request", "[context.request]\nzzz = 1\n"),
    ("context.locale.<tag>", "[context.locale.nl]\nzzz = 1\n"),
    ("context.engine.<id>", "[context.engine.a]\nzzz = 1\n"),
    ("engine", "[[engine]]\nzzz = 1\n"),
    ("workflow", "[workflow]\nzzz = 1\n"),
    ("workflow.state", "[[workflow.state]]\nzzz = 1\n"),
    ("workflow.transition", "[[workflow.transition]]\nzzz = 1\n"),
    ("workflow.role", "[[workflow.role]]\nzzz = 1\n"),
    ("workflow.locale.<tag>", "[workflow.locale.nl]\nzzz = 1\n"),
    ("state", "[state]\nzzz = 1\n"),
    ("checks", "[checks]\nzzz = 1\n"),
    ("checks.<check>", "[checks.length]\nzzz = 1\n"),
    ("glossary", "[glossary]\nzzz = 1\n"),
    ("editor", "[editor]\nzzz = 1\n"),
    ("editor.people.<id>", "[editor.people.a]\nzzz = 1\n"),
    ("editor.github", "[editor.github]\nzzz = 1\n"),
    ("editor.gitlab", "[editor.gitlab]\nzzz = 1\n"),
    ("editor.forgejo", "[editor.forgejo]\nzzz = 1\n"),
    ("editor.oidc", "[editor.oidc]\nzzz = 1\n"),
    ("store", "[store]\nzzz = 1\n"),
    ("publish", "[publish]\nzzz = 1\n"),
    ("typed", "[typed]\nzzz = 1\n"),
    ("typed.ts", "[typed.ts]\nzzz = 1\n"),
    ("typed.php", "[typed.php]\nzzz = 1\n"),
    ("typed.rust", "[typed.rust]\nzzz = 1\n"),
    ("pseudo", "[pseudo]\nzzz = 1\n"),
    ("mcp", "[mcp]\nzzz = true\n"),
    ("screenshots", "[screenshots]\nzzz = 1\n"),
];

/// Tables whose keys are the project's own, such as a locale or an
/// environment, and not settings of Reef's.
const OWN_KEYS: &[&str] = &["route", "workflow.ship", "state.authority"];

#[test]
fn every_setting_is_served_everywhere_or_named_with_its_feature() {
    let project = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n";
    let mut settings = BTreeSet::new();
    for (table, text) in TABLES {
        let text = if table.is_empty() || *table == "project" {
            (*text).to_owned()
        } else {
            format!("{project}{text}")
        };
        let errors = reef_config::read("reef.toml", &text).expect_err(table);
        let fix = &errors.mistakes[0].fix;
        let keys: Vec<&str> = fix.split('`').skip(1).step_by(2).collect();
        assert!(!keys.is_empty(), "{table}: {fix}");
        for key in keys {
            let setting = if table.is_empty() {
                key.to_owned()
            } else {
                format!("{table}.{key}")
            };
            settings.insert(setting);
        }
    }
    // A locale's workflow takes what the project's does.
    let locale: Vec<String> = settings
        .iter()
        .filter_map(|setting| setting.strip_prefix("workflow.locale.<tag>."))
        .map(str::to_owned)
        .collect();
    for key in locale {
        assert!(settings.contains(&format!("workflow.{key}")), "{key}");
        settings.remove(&format!("workflow.locale.<tag>.{key}"));
    }
    let classified: BTreeSet<String> = EVERY_LAYER
        .iter()
        .copied()
        .chain(ASKS.iter().map(|(setting, _)| *setting))
        .map(str::to_owned)
        .collect();
    let unnamed: Vec<&String> = settings.difference(&classified).collect();
    let gone: Vec<&String> = classified.difference(&settings).collect();
    assert!(
        unnamed.is_empty() && gone.is_empty(),
        "name each new setting in EVERY_LAYER, or in ASKS with the feature it asks for and in \
         reef_config::asked: {unnamed:?}; these are no longer settings: {gone:?}"
    );
    for table in OWN_KEYS {
        assert!(settings.contains(*table), "{table}");
    }
    // Every feature is asked for by some setting.
    for feature in Feature::ALL {
        assert!(ASKS.iter().any(|(_, asks)| *asks == feature), "{feature:?}");
    }
}

#[test]
fn whoever_may_sign_in_is_asked_of_a_layer_that_signs_people_in() {
    let text = "[project]\nsource = \"en\"\n[editor]\nauth = [\"github\"]\n\
                [editor.people.ada]\nemail = \"ada@example.test\"\n\
                [editor.github]\nclient_id = \"reef-1\"\n";
    let config = reef_config::read("reef.toml", text).unwrap();
    let asked = reef_config::asked(&config, text);
    let settings: Vec<(Feature, &str)> = asked
        .iter()
        .map(|asked| (asked.feature, asked.setting.as_str()))
        .collect();
    let sign_in = Feature::SignIn;
    assert_eq!(
        settings,
        [
            (sign_in, "editor.auth"),
            (sign_in, "editor.people"),
            (sign_in, "editor.github"),
        ]
    );
}

#[test]
fn an_openid_provider_is_signed_in_at_in_the_container_alone() {
    let text = "[project]\nsource = \"en\"\n[editor]\nauth = [\"oidc\"]\n[editor.oidc]\n\
                client_id = \"reef-1\"\nissuer = \"https://id.example\"\n";
    let refused = |setting: &str, what: &str, layer: &str| {
        format!("fail {setting} asks for {what}, which the {layer} layer cannot serve")
    };
    let provider = ("reef.toml:5:9 `editor.oidc`", Feature::OpenId.name());
    let sign_in = ("reef.toml:4:1 `editor.auth`", Feature::SignIn.name());
    assert_eq!(
        found(text, Layer::Actions),
        [
            refused(sign_in.0, sign_in.1, "actions"),
            refused(provider.0, provider.1, "actions"),
        ]
    );
    assert_eq!(
        found(text, Layer::Serverless),
        [refused(provider.0, provider.1, "serverless")]
    );
    assert_eq!(found(text, Layer::Container), everything(Layer::Container));

    let mut report = Report::new("reef doctor");
    let layer = Layer::Serverless;
    reef_config::served("reef.toml", text, &config(text), layer, &mut report);
    let finding = report.checks()[0].finding();
    assert_eq!(
        finding.means(),
        Some(
            "A provider is asked what it says of itself before anybody signs in, as the \
             container starts; a Worker asks nothing as it starts."
        )
    );
    assert_eq!(
        finding.todo(),
        Some(
            "run Reef on the container layer, the first that serves it, with `layer = \
             \"container\"` in `[project]`, or take `oidc` out of `auth` in `[editor]`, and offer \
             another way"
        )
    );
}
