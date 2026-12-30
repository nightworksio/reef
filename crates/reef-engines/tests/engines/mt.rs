//! Translation APIs, with what each keeps from being translated.

use reef_engines::{EngineError, Said, accept};
use reef_memory::StyleGuide;

use super::*;

/// How Dutch is written here: to a friend.
fn informal() -> StyleGuide {
    StyleGuide::read(
        &locale("nl"),
        "nl.md",
        "+++\nformality = \"informal\"\n+++\n",
    )
    .expect("the guide")
}

#[test]
fn deepl_is_given_the_glossary_it_keeps_the_context_and_the_formality() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/deepl.json"));
    let engines = engines(&config, &wire);
    let deepl = &engines["deepl"];
    let guide = informal();
    let material = Material {
        style: Some(&guide),
        ..project.material(None)
    };
    let count = project.payload_with(&config, "deepl", "invoices.count", "nl", &material);
    let proposal = ask(deepl, &count).expect("a proposal");
    assert_eq!(
        proposal.texts,
        [
            Said::new("one", "Je hebt :count factuur"),
            Said::new("other", "Je hebt :count facturen"),
        ]
    );
    assert_eq!(
        (proposal.confidence, proposal.engine.as_str()),
        (None, "deepl")
    );
    assert!(accept(&count, proposal, Guides::default(), &config.checks).is_ok());
    // The glossary was made once, and is known from then on.
    assert!(ask(deepl, &count).is_ok());
    let pay = project.payload(&config, "deepl", "invoices.pay", "nl");
    let paid = ask(deepl, &pay).expect("a proposal");
    assert_eq!(paid.texts, [Said::new("", "Betaal <b>nu</b>")]);
    let quota = ask(deepl, &pay);
    assert!(
        matches!(quota, Err(EngineError::Status { status: 456, .. })),
        "{quota:?}"
    );
    assert_eq!(
        ask(deepl, &pay),
        Err(EngineError::Malformed(
            "the answer has no text 1".to_owned()
        ))
    );
    wire.finish();
    assert!(wire.bodies()[4].contains("password=[REDACTED]"));
}

#[test]
fn deepl_is_asked_where_its_key_says_and_without_a_glossary_where_it_is_off() {
    let project = Project::new();
    let wire = Wire::new(
        r#"{ "version": 1, "exchanges": [
            { "request": { "method": "POST", "url": "https://api-free.deepl.com/v2/translate",
                "headers": ["Authorization: DeepL-Auth-Key [REDACTED:DEEPL_KEY]"],
                "body": { "text": ["{\"text\": [\"Invoices\"], \"source_lang\": \"EN\", \"target_lang\": \"PT-BR\", \"tag_handling\": \"xml\", \"ignore_tags\": [\"x\"], \"context\": \"Key: invoices.title\", \"glossary_id\": \"fixed\"}"] } },
              "response": { "status": 200, "headers": [], "body": { "text": ["{\"translations\": [{\"text\": \"Faturas\"}]}"] } } },
            { "request": { "method": "POST", "url": "https://api-free.deepl.com/v2/translate",
                "headers": ["Authorization: DeepL-Auth-Key [REDACTED:DEEPL_KEY]"],
                "body": { "text": ["{\"text\": [\"You have <x id=\\\"0\\\">:count</x> invoice\", \"You have <x id=\\\"0\\\">:count</x> invoices\"], \"source_lang\": \"EN\", \"target_lang\": \"DE\", \"tag_handling\": \"xml\", \"ignore_tags\": [\"x\"], \"context\": \"Above the list of a customer's invoices.\\nKey: invoices.count\"}"] } },
              "response": { "status": 200, "headers": [], "body": { "text": ["{\"translations\": [{\"text\": \"a\"}]}"] } } }
        ] }"#,
    );
    let text = "[project]\nsource = \"en\"\nlocales = [\"pt-BR\", \"de\"]\n[context]\nlevel = 1\n\
         [[engine]]\nid = \"fixed\"\nkind = \"deepl\"\nsecret = \"DEEPL_KEY\"\nglossary = \"fixed\"\n\
         [[engine]]\nid = \"none\"\nkind = \"deepl\"\nsecret = \"DEEPL_KEY\"\nglossary = \"off\"\n";
    let config = reef_config::read("reef.toml", text).expect("a config");
    let secrets = FakeSecrets::default().with("DEEPL_KEY", "test:fx");
    let (engines, _) = now(reef_engines::build(&config, &secrets, network(&wire)));
    let title = project.payload(&config, "fixed", "invoices.title", "pt-BR");
    assert_eq!(
        ask(&engines["fixed"], &title).expect("one").texts,
        [Said::new("", "Faturas")]
    );
    let count = project.payload(&config, "none", "invoices.count", "de");
    assert_eq!(
        ask(&engines["none"], &count),
        Err(EngineError::Malformed(
            "the answer has no text 2".to_owned()
        ))
    );
    wire.finish();
}

#[test]
fn google_is_given_its_glossary_and_keeps_what_says_translate_no() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/google.json"));
    let engines = engines(&config, &wire);
    let payload = project.payload(&config, "google", "invoices.pay", "de");
    let proposal = ask(&engines["google"], &payload).expect("a proposal");
    assert_eq!(proposal.texts, [Said::new("", "Jetzt <b>zahlen</b>")]);
    wire.finish();
}

#[test]
fn azure_keeps_the_syntax_of_an_icu_message_and_lacks_what_the_source_has_not() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/azure.json"));
    let engines = engines(&config, &wire);
    let payload = project.payload(&config, "azure", "files", "pl");
    let proposal = ask(&engines["azure"], &payload).expect("a proposal");
    assert_eq!(
        proposal.texts,
        [Said::new(
            "",
            "{count, plural, one {# plik} other {# pliku}}"
        )]
    );
    let problems =
        accept(&payload, proposal, Guides::default(), &config.checks).expect_err("Polish has more");
    let found: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        found,
        [
            "the language has this category, and there is no variant for it: `few` (plurals)",
            "the language has this category, and there is no variant for it: `many` (plurals)",
        ]
    );
    wire.finish();
}

#[test]
fn libretranslate_on_this_machine_is_sent_its_key_in_a_sealed_body() {
    let (project, config) = (Project::new(), config(""));
    let wire = Wire::new(include_str!("../cassettes/libretranslate.json"));
    let engines = engines(&config, &wire);
    let payload = project.payload(&config, "libre", "invoices.paid", "de");
    let proposal = ask(&engines["libre"], &payload).expect("a proposal");
    assert_eq!(proposal.texts, [Said::new("", "Bezahlt am :date")]);
    let refused = ask(&engines["libre"], &payload);
    assert!(
        matches!(refused, Err(EngineError::Status { status: 400, .. })),
        "{refused:?}"
    );
    wire.finish();
    let sent = wire.sent.lock().expect("the requests");
    assert!(sent.iter().all(|request| request.sealed));
}

#[test]
fn google_without_a_glossary_and_a_glossary_deepl_made_without_an_id() {
    let project = Project::new();
    let wire = Wire::new(
        r#"{ "version": 1, "exchanges": [
            { "request": { "method": "POST", "url": "https://translation.googleapis.com/v3/projects/p/locations/global:translateText",
                "headers": ["Authorization: Bearer [REDACTED:GOOGLE_TOKEN]"], "body": { "text": ["[REDACTED]"] } },
              "response": { "status": 200, "headers": [], "body": { "text": ["{\"translations\": [{\"translatedText\": \"Rechnungen\"}]}"] } } },
            { "request": { "method": "POST", "url": "https://translation.googleapis.com/v3/projects/p/locations/global:translateText",
                "headers": ["Authorization: Bearer [REDACTED:GOOGLE_TOKEN]"], "body": { "text": ["[REDACTED]"] } },
              "response": { "status": 200, "headers": [], "body": { "text": ["<html>Sign in</html>"] } } },
            { "request": { "method": "GET", "url": "https://api.deepl.com/v3/glossaries",
                "headers": ["Authorization: DeepL-Auth-Key [REDACTED:DEEPL_KEY]"], "body": { "text": [] } },
              "response": { "status": 200, "headers": [], "body": { "text": ["{\"glossaries\": []}"] } } },
            { "request": { "method": "POST", "url": "https://api.deepl.com/v3/glossaries",
                "headers": ["Authorization: DeepL-Auth-Key [REDACTED:DEEPL_KEY]"], "body": { "text": ["[REDACTED]"] } },
              "response": { "status": 201, "headers": [], "body": { "text": ["{}"] } } }
        ] }"#,
    );
    let text = "[project]\nsource = \"en\"\nlocales = [\"de\"]\n[context]\nlevel = 1\n\
                [[engine]]\nid = \"google\"\nkind = \"google\"\nsecret = \"GOOGLE_TOKEN\"\nproject = \"p\"\n\
                [[engine]]\nid = \"deepl\"\nkind = \"deepl\"\nsecret = \"DEEPL_KEY\"\n";
    let config = reef_config::read("reef.toml", text).expect("a config");
    let (engines, _) = now(reef_engines::build(&config, &secrets(), network(&wire)));
    let title = project.payload(&config, "google", "invoices.title", "de");
    let proposal = ask(&engines["google"], &title).expect("a proposal");
    assert_eq!(proposal.texts, [Said::new("", "Rechnungen")]);
    assert!(
        !wire.bodies()[0].contains("glossary"),
        "{}",
        wire.bodies()[0]
    );
    assert!(
        matches!(
            ask(&engines["google"], &title),
            Err(EngineError::Malformed(_))
        ),
        "a page that is no JSON"
    );
    let count = project.payload(&config, "deepl", "invoices.count", "de");
    assert_eq!(
        ask(&engines["deepl"], &count),
        Err(EngineError::Malformed(
            "the glossary that was made has no id".to_owned()
        ))
    );
    wire.finish();
}

#[test]
fn deepl_is_given_one_glossary_for_the_terms_of_every_message_of_a_call() {
    let terms = "[[term]]\nsource = \"invoice\"\nlocale.nl = { use = \"factuur\" }\n\
                 [[term]]\nsource = \"paid\"\nlocale.nl = { use = \"betaald\" }\n\
                 [[term]]\nsource = \"on\"\nlocale.nl = { use = \"op\\tde\" }\n";
    let project = Project {
        glossary: reef_memory::Glossary::read("glossary.toml", terms).expect("the glossary"),
        ..Project::new()
    };
    let config = config("");
    let exchange = |method: &str, path: &str, answer: &str| {
        let body = if method == "GET" {
            ""
        } else {
            "\"[REDACTED]\""
        };
        format!(
            r#"{{ "request": {{ "method": "{method}", "url": "https://api.deepl.com{path}",
                "headers": ["Authorization: DeepL-Auth-Key [REDACTED:DEEPL_KEY]"], "body": {{ "text": [{body}] }} }},
              "response": {{ "status": 200, "headers": [], "body": {{ "text": [{}] }} }} }}"#,
            serde_json::Value::from(answer)
        )
    };
    let exchanges = [
        exchange("GET", "/v3/glossaries", r#"{"glossaries": []}"#),
        exchange("POST", "/v3/glossaries", r#"{"glossary_id": "one"}"#),
        exchange(
            "POST",
            "/v2/translate",
            r#"{"translations": [{"text": "a"}, {"text": "b"}]}"#,
        ),
        exchange(
            "POST",
            "/v2/translate",
            r#"{"translations": [{"text": "c"}]}"#,
        ),
    ]
    .join(", ");
    let wire = Wire::new(&format!(
        r#"{{ "version": 1, "exchanges": [{exchanges}] }}"#
    ));
    let engines = engines(&config, &wire);
    let count = project.payload(&config, "deepl", "invoices.count", "nl");
    let paid = project.payload(&config, "deepl", "invoices.paid", "nl");
    let asks = [&count, &paid].map(|payload| Ask {
        payload,
        draft: None,
    });
    let proposed = now(engines["deepl"].propose(&asks));
    assert!(
        proposed.answers.iter().all(Result::is_ok),
        "{:?}",
        proposed.answers
    );
    wire.finish();
    let bodies = wire.bodies();
    assert!(
        bodies[1].contains(r"invoice\tfactuur\npaid\tbetaald"),
        "{}",
        bodies[1]
    );
    // A tab would make three columns of two, so that term is left out.
    assert!(!bodies[1].contains("op"), "{}", bodies[1]);
    for body in &bodies[2..] {
        assert!(body.contains(r#""glossary_id":"one""#), "{body}");
    }
}

#[test]
fn a_message_its_markup_cannot_hold_is_not_sent_without_what_it_cannot() {
    let mut project = Project::new();
    let odd = Message::new(Syntax::Plain, "Ring\u{7} the bell");
    project.english.entries.push(entry("bell", odd, None));
    let config = config("");
    let wire = Wire::new(r#"{"version": 1, "exchanges": []}"#);
    let engines = engines(&config, &wire);
    let payload = project.payload(&config, "azure", "bell", "nl");
    let (answered, spent) = ask_counting(&engines["azure"], &payload);
    assert!(
        matches!(&answered, Err(EngineError::Unsendable(why)) if why.starts_with("U+0007")),
        "{answered:?}"
    );
    assert_eq!(spent, 0);
    wire.finish();
}
