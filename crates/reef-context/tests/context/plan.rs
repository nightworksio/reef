//! The plan `reef.toml` makes for one engine and one locale.

use reef_config::{Provider, Service};
use reef_context::PerRequest;

use super::*;

fn plan(config: &Config, engine: &str, tag: &str) -> Plan {
    Plan::for_engine(config, engine, &locale(tag)).expect("the engine")
}

#[test]
fn without_a_word_in_reef_toml_each_engine_has_the_standard_preset() {
    let config = config("");
    assert_eq!(
        plan(&config, "claude", "nl"),
        Plan {
            level: ContextLevel::Code,
            audience: Audience::Llm,
            request: PerRequest::Tokens(4_000),
            suggestions: 3,
            usages: 3,
            lines: 3,
            neighbours: 6,
        }
    );
    assert_eq!(
        plan(&config, "deepl", "nl"),
        Plan {
            audience: Audience::Mt(Takes {
                context: true,
                glossary: true,
                formality: true,
            }),
            request: PerRequest::Chars(2_000),
            ..plan(&config, "claude", "nl")
        }
    );
    assert_eq!(
        plan(&config, "local", "nl").audience,
        Audience::Mt(Takes::default())
    );
    assert_eq!(Plan::for_engine(&config, "human", &locale("nl")), None);
}

#[test]
fn the_presets() {
    let counts = |preset| {
        let plan = Plan::preset(preset, Audience::Llm, ContextLevel::Code);
        let mt = Plan::preset(preset, Audience::Mt(Takes::default()), ContextLevel::Code);
        (
            plan.request,
            mt.request,
            plan.suggestions,
            plan.usages,
            plan.lines,
            plan.neighbours,
        )
    };
    assert_eq!(
        counts(ContextPreset::Lean),
        (
            PerRequest::Tokens(1_500),
            PerRequest::Chars(1_000),
            1,
            1,
            2,
            2
        )
    );
    assert_eq!(
        counts(ContextPreset::Rich),
        (
            PerRequest::Tokens(12_000),
            PerRequest::Chars(5_000),
            5,
            5,
            6,
            12
        )
    );
}

#[test]
fn every_service_is_an_audience() {
    let llm = Service::Llm {
        provider: Provider::Mistral,
        model: "m".to_owned(),
    };
    let takes = |service: &Service| match Audience::of(service) {
        Audience::Llm => None,
        Audience::Mt(takes) => Some((takes.context, takes.glossary, takes.formality)),
    };
    assert_eq!(takes(&llm), None);
    assert_eq!(takes(&Service::Deepl), Some((true, true, true)));
    assert_eq!(takes(&Service::Google), Some((false, true, false)));
    assert_eq!(takes(&Service::Azure), Some((false, false, false)));
}

#[test]
fn a_locale_asks_for_a_level_and_an_engine_caps_it() {
    let config = config(
        "[context]\nlevel = 1\n[context.locale.uk]\nlevel = 3\n[context.engine.deepl]\nlevel = 2\n",
    );
    let level = |engine, tag| plan(&config, engine, tag).level;
    assert_eq!(level("claude", "nl"), ContextLevel::Memory);
    assert_eq!(level("claude", "uk"), ContextLevel::Screenshots);
    assert_eq!(level("deepl", "nl"), ContextLevel::Memory);
    assert_eq!(level("deepl", "uk"), ContextLevel::Code);
}

#[test]
fn an_engines_own_setting_comes_before_reef_tomls() {
    let config = config(
        "[context]\npreset = \"lean\"\nrequest = { tokens = 2_000 }\nsuggestions = 2\nusages = 4\n\
         [context.engine.claude]\nlines = 9\nneighbours = 1\n\
         [context.engine.deepl]\npreset = \"rich\"\nusages = 1\n",
    );
    assert_eq!(
        plan(&config, "claude", "nl"),
        Plan {
            level: ContextLevel::Code,
            audience: Audience::Llm,
            request: PerRequest::Tokens(2_000),
            suggestions: 2,
            usages: 4,
            lines: 9,
            neighbours: 1,
        }
    );
    let local = plan(&config, "local", "nl");
    assert_eq!(
        (local.request, local.lines, local.neighbours),
        (PerRequest::Tokens(2_000), 2, 2),
        "the lean preset of reef.toml, with what it sets"
    );
    let deepl = plan(&config, "deepl", "nl");
    assert_eq!(
        (deepl.request, deepl.suggestions, deepl.usages, deepl.lines),
        (PerRequest::Chars(5_000), 5, 1, 6),
        "an engine that names a preset takes all of it"
    );
}
