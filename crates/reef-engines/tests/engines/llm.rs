//! Language models, each through its own API, held to a JSON schema.

use reef_config::PerRequest;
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
    let (answered, spent) = ask_counting(claude, &payload);
    let proposal = answered.expect("a proposal");
    assert_eq!(spent, 450);
    assert_eq!(
        proposal,
        Proposal {
            engine: "claude".to_owned(),
            texts: vec![Said::new("", "Betaal <b>nu</b>")],
            confidence: Some(92),
            note: Some("Informal, as the rest of the app.".to_owned()),
        }
    );
    let translation =
        accept(&payload, proposal, Guides::default(), &config.checks).expect("it passes");
    assert_eq!(translation.texts(), [Said::new("", "Betaal <b>nu</b>")]);
    // What was declined or cut off was paid for all the same.
    assert_eq!(
        ask_counting(claude, &payload),
        (
            Err(EngineError::Refused("I can't help with that.".to_owned())),
            421
        )
    );
    assert_eq!(
        ask_counting(claude, &payload),
        (Err(EngineError::Truncated), 1436)
    );
    assert!(matches!(
        ask(claude, &payload),
        Err(EngineError::Malformed(_))
    ));
    let (overloaded, spent) = ask_counting(claude, &payload);
    assert_eq!(spent, 0, "a service that turned it away counted nothing");
    assert!(
        matches!(&overloaded, Err(EngineError::Status { status: 529, said }) if said.contains("Overloaded")),
        "{overloaded:?}"
    );
    let (unanswered, spent) = ask_counting(claude, &payload);
    assert!(matches!(unanswered, Err(EngineError::Unanswered(_))));
    assert!(spent > 0, "it was sent, so it may have been paid for");
    wire.finish();
    let bodies = wire.bodies();
    assert!(bodies[0].contains("password=[REDACTED]"), "{}", bodies[0]);
}

#[test]
fn openai_answers_through_the_responses_api_with_every_plural_its_file_shows() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/openai.json"));
    let engines = engines(&config, &wire);
    let gpt = &engines["gpt"];
    let payload = project.payload(&config, "gpt", "invoices.count", "pl");
    let (answered, spent) = ask_counting(gpt, &payload);
    let proposal = answered.expect("a proposal");
    assert_eq!(
        (proposal.confidence, proposal.note.as_deref(), spent),
        (Some(80), None, 626)
    );
    let translation =
        accept(&payload, proposal, Guides::default(), &config.checks).expect("it passes");
    let whens: Vec<&str> = translation
        .texts()
        .iter()
        .map(|said| said.when.as_str())
        .collect();
    // Laravel shows a Polish plural by three places, and not by the four
    // of CLDR.
    assert_eq!(whens, ["one", "few", "many"]);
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
    let (answered, spent) = ask_counting(mistral, &payload);
    let proposal = answered.expect("a proposal");
    assert_eq!(spent, 532);
    assert!(accept(&payload, proposal, Guides::default(), &config.checks).is_ok());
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
        .answers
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
    assert_eq!(both.spent, 680, "what a request cost is counted once");
    let half = now(ollama.propose(&asks)).answers;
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
        let answered = now(engines["ollama"].propose(&asks)).answers;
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
    // A model's says what every request tells it, by a digest, so that an
    // answer to other instructions or another schema is not used again.
    let versions: Vec<(String, Kind)> = engines
        .values()
        .map(|engine| {
            let version = engine.version();
            let Some((set_up, told)) = version.split_once("; told ") else {
                return (version, engine.kind());
            };
            assert_eq!(told.len(), 16, "{told}");
            (set_up.to_owned(), engine.kind())
        })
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
                "openai https://api.openai.com/v1; gpt-6.2-astra; 1024 tokens".to_owned(),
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
    wire.finish();
}

#[test]
fn a_model_no_provider_names_is_never_asked_for() {
    let (project, config) = (Project::new(), config(""));
    let payload = project.payload(&config, "gpt", "invoices.title", "nl");
    let mut config = config;
    let gpt = config.engines.get_mut("gpt").expect("gpt");
    if let reef_config::Service::Llm { model, .. } = &mut gpt.service {
        "two\nlines".clone_into(model);
    }
    let wire = Wire::new(r#"{"version": 1, "exchanges": []}"#);
    let engines = engines(&config, &wire);
    let (answered, spent) = ask_counting(&engines["gpt"], &payload);
    assert!(
        matches!(&answered, Err(EngineError::Unready(why)) if why.contains("model")),
        "{answered:?}"
    );
    assert_eq!(spent, 0);
    wire.finish();
}

#[test]
fn a_key_the_service_repeats_is_in_no_error() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(
        r#"{ "version": 1, "exchanges": [
            { "request": { "method": "POST", "url": "https://api.mistral.ai/v1/chat/completions",
                "headers": ["Authorization: Bearer [REDACTED:MISTRAL_API_KEY]"], "body": { "text": ["[REDACTED]"] } },
              "response": { "status": 401, "headers": [], "body": { "text": ["{\"message\": \"no such account: test-mistral\"}"] } } },
            { "request": { "method": "POST", "url": "https://api.deepl.com/v2/translate",
                "headers": ["Authorization: DeepL-Auth-Key [REDACTED:DEEPL_KEY]"], "body": { "text": ["[REDACTED]"] } },
              "response": { "status": 403, "headers": [], "body": { "text": ["{\"message\": \"no such account: test-deepl\"}"] } } }
        ] }"#,
    );
    let engines = engines(&config, &wire);
    for (engine, key, status) in [
        ("mistral", "test-mistral", 401),
        ("deepl", "test-deepl", 403),
    ] {
        let payload = project.payload(&config, engine, "invoices.title", "nl");
        let (answered, spent) = ask_counting(&engines[engine], &payload);
        let Err(EngineError::Status { status: was, said }) = answered else {
            panic!("{answered:?}");
        };
        assert_eq!((was, spent), (status, 0));
        assert!(said.contains("no such account"), "{said}");
        assert!(!said.contains(key), "{said}");
    }
    wire.finish();
}

/// How many requests Ollama is sent for `asks`, `batch` at a time. Nothing
/// answers them.
pub(crate) fn requests(config: &Config, batch: u32, asks: &[Ask<'_>]) -> usize {
    let mut config = config.clone();
    let ollama = config.engines.get_mut("ollama").expect("ollama");
    ollama.settings.batch = batch;
    let wire = Wire::new(r#"{"version": 1, "exchanges": []}"#).strays_answered();
    let engines = engines(&config, &wire);
    let answers = now(engines["ollama"].propose(asks)).answers;
    assert_eq!(answers.len(), asks.len());
    wire.finish();
    wire.bodies().len()
}

#[test]
fn a_request_carries_as_many_messages_as_fit_it_and_no_more() {
    let (project, config) = (Project::new(), config(""));
    let mut payloads: Vec<Payload> = ["invoices.count", "invoices.paid", "invoices.title"]
        .into_iter()
        .map(|key| project.payload(&config, "ollama", key, "de"))
        .collect();
    let sizes: Vec<u32> = payloads.iter().map(|payload| payload.fit.size).collect();
    let mut sent = |budget: u32| {
        for payload in &mut payloads {
            payload.fit.request = PerRequest::Tokens(budget);
        }
        let asks: Vec<Ask<'_>> = payloads
            .iter()
            .map(|payload| Ask {
                payload,
                draft: None,
            })
            .collect();
        requests(&config, 10, &asks)
    };
    let all = sizes.iter().sum();
    assert_eq!(sent(all), 1, "exactly what it may carry");
    assert_eq!(sent(all - 1), 2);
    assert_eq!(sent(sizes[1] + sizes[2]), 2, "the last two go together");
    assert_eq!(sent(1), 3, "one that is over alone goes alone");
}

#[test]
fn a_request_carries_no_more_messages_than_a_batch() {
    let (project, config) = (Project::new(), config(""));
    let payload = project.payload(&config, "ollama", "invoices.title", "de");
    let ask = Ask {
        payload: &payload,
        draft: None,
    };
    let sent = |messages: usize| requests(&config, 2, &vec![ask; messages]);
    assert_eq!([0, 1, 2, 3, 4, 5].map(sent), [0, 1, 1, 2, 2, 3]);
}

/// A picture of every message, with `bytes` where an engine is to have it.
struct Pictured(Option<Vec<u8>>);

impl reef_context::Screens for Pictured {
    fn screenshot(&self, _: &Key, _: &Locale) -> Option<reef_context::Screenshot> {
        Some(reef_context::Screenshot {
            digest: "5e1f".to_owned(),
            media_type: "image/png".to_owned(),
            bytes: self.0.clone().map(Into::into),
        })
    }
}

#[test]
fn a_model_is_sent_the_picture_of_a_message_only_where_there_are_bytes_to_send() {
    let (project, mut config) = (Project::new(), config(""));
    config.context.levels.default = reef_model::ContextLevel::Screenshots;
    let sent = |bytes: Option<Vec<u8>>| {
        let screens = Pictured(bytes);
        let material = Material {
            screens: Some(&screens),
            ..project.material(None)
        };
        let payload = project.payload_with(&config, "claude", "invoices.pay", "nl", &material);
        assert!(
            !format!("{payload:?}").contains("137, 80"),
            "no log shows it"
        );
        let wire = Wire::new(r#"{"version": 1, "exchanges": []}"#).strays_answered();
        let engines = engines(&config, &wire);
        let asks = [Ask {
            payload: &payload,
            draft: None,
        }];
        now(engines["claude"].propose(&asks));
        wire.finish();
        wire.bodies().concat()
    };
    let with = sent(Some(vec![137, 80]));
    assert!(with.contains("iVA="), "{with}");
    assert!(
        with.contains("Message 1 in the running app, in the box:"),
        "{with}"
    );
    let without = sent(None);
    assert!(!without.contains("in the running app"), "{without}");
    assert!(!without.contains("\"image\""), "{without}");
}
