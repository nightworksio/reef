//! Language models, each through its own API, held to a JSON schema.

use reef_engines::{EngineError, Said, accept, schema};
use serde_json::Value;

use super::*;

#[test]
fn anthropic_answers_in_the_schema_and_is_told_nothing_unredacted() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/anthropic.json"));
    let engines = engines(&config, &wire);
    let claude = &engines["claude"];
    let payload = project.payload(&config, "claude", "invoices.pay", "nl");
    let proposal = ask(claude, &payload).expect("a proposal");
    assert_eq!(
        proposal,
        Proposal {
            engine: "claude".to_owned(),
            texts: vec![Said::new("", "Betaal <b>nu</b>")],
            confidence: Some(92),
            note: Some("Informal, as the rest of the app.".to_owned()),
            spent: 450,
        }
    );
    let translation = accept(&payload, proposal, &config.checks).expect("it passes");
    assert_eq!(translation.texts(), [Said::new("", "Betaal <b>nu</b>")]);
    assert_eq!(
        ask(claude, &payload),
        Err(EngineError::Refused("I can't help with that.".to_owned()))
    );
    assert_eq!(ask(claude, &payload), Err(EngineError::Truncated));
    assert!(matches!(
        ask(claude, &payload),
        Err(EngineError::Malformed(_))
    ));
    let overloaded = ask(claude, &payload);
    assert!(
        matches!(&overloaded, Err(EngineError::Status { status: 529, said }) if said.contains("Overloaded")),
        "{overloaded:?}"
    );
    assert!(matches!(
        ask(claude, &payload),
        Err(EngineError::Unanswered(_))
    ));
    wire.finish();
    let sent = wire.bodies();
    assert!(sent[0].contains("password=[REDACTED]"), "{}", sent[0]);
}

#[test]
fn openai_answers_through_the_responses_api_with_every_plural_of_the_language() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/openai.json"));
    let engines = engines(&config, &wire);
    let gpt = &engines["gpt"];
    let payload = project.payload(&config, "gpt", "invoices.count", "pl");
    let proposal = ask(gpt, &payload).expect("a proposal");
    assert_eq!(
        (
            proposal.confidence,
            proposal.note.as_deref(),
            proposal.spent
        ),
        (Some(80), None, 626)
    );
    let translation = accept(&payload, proposal, &config.checks).expect("it passes");
    let whens: Vec<&str> = translation
        .texts()
        .iter()
        .map(|said| said.when.as_str())
        .collect();
    assert_eq!(whens, ["one", "few", "many", "other"]);
    assert_eq!(
        ask(gpt, &payload),
        Err(EngineError::Refused(
            "I'm sorry, I cannot help with that.".to_owned()
        ))
    );
    assert_eq!(ask(gpt, &payload), Err(EngineError::Truncated));
    assert!(matches!(ask(gpt, &payload), Err(EngineError::Malformed(_))));
    wire.finish();
}

#[test]
fn mistral_answers_an_icu_message_through_the_chat_api() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/mistral.json"));
    let engines = engines(&config, &wire);
    let mistral = &engines["mistral"];
    let payload = project.payload(&config, "mistral", "files", "pl");
    let proposal = ask(mistral, &payload).expect("a proposal");
    assert_eq!(proposal.spent, 532);
    assert!(accept(&payload, proposal, &config.checks).is_ok());
    assert_eq!(
        ask(mistral, &payload),
        Err(EngineError::Refused("I can't translate this.".to_owned()))
    );
    assert_eq!(ask(mistral, &payload), Err(EngineError::Truncated));
    assert!(matches!(
        ask(mistral, &payload),
        Err(EngineError::Malformed(_))
    ));
    wire.finish();
}

#[test]
fn ollama_is_asked_for_several_messages_at_once_on_this_machine() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/ollama.json"));
    let engines = engines(&config, &wire);
    let ollama = &engines["ollama"];
    let paid = project.payload(&config, "ollama", "invoices.paid", "de");
    let title = project.payload(&config, "ollama", "invoices.title", "de");
    let asks = [
        Ask {
            payload: &paid,
            draft: None,
        },
        Ask {
            payload: &title,
            draft: None,
        },
    ];
    let both = now(ollama.propose(&asks));
    let texts: Vec<Vec<Said>> = both
        .iter()
        .map(|one| one.clone().expect("a proposal").texts)
        .collect();
    assert_eq!(
        texts,
        [
            vec![Said::new("", "Bezahlt am :date")],
            vec![Said::new("", "Rechnungen")]
        ]
    );
    let spent: Vec<u64> = both.iter().flatten().map(|one| one.spent).collect();
    assert_eq!(spent, [680, 0], "what a request cost is counted once");
    let half = now(ollama.propose(&asks));
    assert!(half[0].is_ok());
    assert_eq!(
        half[1],
        Err(EngineError::Malformed(
            "there is no translation of message 2".to_owned()
        ))
    );
    assert!(matches!(ask(ollama, &paid), Err(EngineError::Malformed(_))));
    wire.finish();
}

#[test]
fn messages_are_asked_for_apart_where_a_batch_or_the_budget_says() {
    let project = Project::new();
    let wire = Wire::new(include_str!("../cassettes/ollama-split.json"));
    for more in ["[context.engine.ollama]\nrequest = { tokens = 60 }\n", ""] {
        let config = config(more);
        let config = if more.is_empty() {
            let mut config = config;
            let ollama = config.engines.get_mut("ollama").expect("ollama");
            ollama.settings.batch = 1;
            config
        } else {
            config
        };
        let engines = engines(&config, &wire);
        let paid = project.payload(&config, "ollama", "invoices.paid", "de");
        let title = project.payload(&config, "ollama", "invoices.title", "de");
        assert!(
            !paid.fit.over() && !title.fit.over(),
            "{} {}",
            paid.fit.size,
            title.fit.size
        );
        let asks = [
            Ask {
                payload: &paid,
                draft: None,
            },
            Ask {
                payload: &title,
                draft: None,
            },
        ];
        let answered = now(engines["ollama"].propose(&asks));
        assert!(answered.iter().all(Result::is_ok), "{answered:?}");
    }
    wire.finish();
}

#[test]
fn the_schema_is_one_every_api_holds_strictly() {
    fn strict(value: &Value) {
        if value.get("type") == Some(&Value::from("object")) {
            let properties = value["properties"].as_object().expect("properties");
            let required: Vec<&str> = value["required"]
                .as_array()
                .expect("required")
                .iter()
                .map(|name| name.as_str().expect("a name"))
                .collect();
            let mut names: Vec<&str> = properties.keys().map(String::as_str).collect();
            names.sort_unstable();
            let mut required = required;
            required.sort_unstable();
            assert_eq!(names, required, "every property is required");
            assert_eq!(value["additionalProperties"], Value::Bool(false));
            properties.values().for_each(strict);
        }
        if let Some(items) = value.get("items") {
            strict(items);
        }
    }
    strict(&schema());
}

#[test]
fn an_engine_says_what_it_is_for_the_cache() {
    let config = config("");
    let wire = Wire::new(r#"{"version": 1,"exchanges":[]}"#);
    let engines = engines(&config, &wire);
    let versions: Vec<(String, Kind)> = engines
        .values()
        .map(|engine| (engine.version(), engine.kind()))
        .collect();
    assert_eq!(
        versions,
        [
            ("azure 3.0 html".to_owned(), Kind::Mt),
            (
                "anthropic 2026-10-21; claude-sonnet-5-5; 1024 tokens".to_owned(),
                Kind::Llm
            ),
            ("deepl v2 xml; glossary Sync".to_owned(), Kind::Mt),
            (
                "google v3 html; reef-test/us-central1; glossary Some(\"terms\")".to_owned(),
                Kind::Mt
            ),
            (
                "openai responses; gpt-6.2-astra; 1024 tokens".to_owned(),
                Kind::Llm
            ),
            (
                "libretranslate html; http://localhost:5000".to_owned(),
                Kind::Mt
            ),
            (
                "chat https://api.mistral.ai/v1; mistral-medium-latest; 1024 tokens".to_owned(),
                Kind::Llm
            ),
            (
                "chat http://localhost:11434/v1; qwen3; 1024 tokens".to_owned(),
                Kind::Llm
            ),
        ]
    );
    let ids: Vec<&str> = engines.values().map(Engine::id).collect();
    assert_eq!(
        ids,
        [
            "azure", "claude", "deepl", "google", "gpt", "libre", "mistral", "ollama"
        ]
    );
}
