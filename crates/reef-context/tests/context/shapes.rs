//! What the shapes of `lunarlight-redact` take out of context, and what they
//! leave: every kind of credential and personal number goes, and the
//! placeholders and the words of a catalog stay.

use reef_context::{ContextPreset, render};

use super::*;

/// The payload of `message`, for a language model that is told nothing else.
fn alone(message: Message) -> Payload {
    let project = Project::new();
    let entry = entry("app.message", message, None);
    let target = locale("nl");
    let subject = Subject {
        catalog: &project.english,
        format: FormatId::LaravelPhp,
        entry: &entry,
        target: &target,
        translations: None,
        max_length: None,
    };
    let plan = llm(ContextLevel::Text);
    reef_context::assemble(&subject, &Material::default(), &plan, &redactor())
}

/// One of each shape that is told by its form and not by a word beside it.
/// Each is made up, and written with a seam.
fn shapes() -> Vec<String> {
    [
        "sk-an<>t-api03-9fJ2kLm4Np6Qr8St0Uv2Wx4Yz6Ab8Cd0Ef2G",
        "sk-pr<>oj-9fJ2kLm4Np6Qr8St0Uv2Wx4Yz6Ab8Cd0Ef2G",
        "np<>m_9fJ2kLm4Np6Qr8St0Uv2Wx4Yz6Ab8Cd0Ef2Gh4Ij",
        "eyJ<>hbGciOiJIUzI1NiJ9.eyJ<>zdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVPmB92K27uhbUJU1p1rwW1gFWFOEjXk",
        "NL91 AB<>NA 0417 1643 00",
        "NL91AB<>NA0417164300",
        "1112<>22333",
    ]
    .iter()
    .map(|shape| joined(shape))
    .collect()
}

#[test]
fn every_shape_is_taken_out_of_a_message_and_out_of_code() {
    for shape in shapes() {
        let payload = alone(plain(&format!("Yours is {shape} for :name")));
        assert_eq!(
            payload.message.texts[0].text.as_str(),
            "Yours is [REDACTED] for :name"
        );
        assert!(payload.redactions.message, "{shape}");
        let mut code = scanned();
        for text in code.files.values_mut() {
            *text = text.replace("Invoice::count()", &format!("'{shape}'"));
            *text = text.replace("=== 0", &format!("=== '{shape}'"));
        }
        let project = Project::with(code, MEMORY);
        for plan in [
            llm(ContextLevel::Code),
            Plan::preset(ContextPreset::Rich, Audience::Llm, ContextLevel::Code),
        ] {
            let payload = project.payload("invoices.count", &plan);
            let (text, json) = (render::text(&payload), render::json(&payload));
            assert!(text.as_str().contains("$count"), "the code is shown");
            for sent in [text, json] {
                assert!(!sent.as_str().contains(&shape), "{shape} is in:\n{sent}");
            }
        }
    }
}

#[test]
fn the_placeholders_and_the_words_of_a_catalog_are_left_as_they_are() {
    let texts = [
        "Password: :password",
        "Your password: {password}",
        "Password: {{password}}",
        "Token: %s",
        "Password: required",
        "The password must be at least :min characters.",
        "API key: <code>{key}</code>",
        "Session: {id}",
        "Bearer :token",
        "Secret: {{ secret }}",
        "Your BSN is :bsn",
        "IBAN: {iban}",
        "Subject: :subject",
        "@:common.password: {password}",
        "https://example.com/reset?token=:token",
        "<a href=\"/reset?token={token}\">Reset</a>",
    ];
    for text in texts {
        let payload = alone(plain(text));
        assert_eq!(payload.message.texts[0].text.as_str(), text);
        assert!(!payload.redactions.message, "{text}");
        assert!(payload.redactions.report.is_empty(), "{text}");
    }
    for text in [
        "{count, plural, one {# token} other {# tokens}}",
        "{password, select, weak {Too weak} other {Strong}}",
    ] {
        let payload = alone(Message::new(Syntax::Icu, text));
        assert_eq!(payload.message.texts[0].text.as_str(), text);
        assert!(!payload.redactions.message, "{text}");
    }
}

#[test]
fn a_message_that_lost_a_condition_is_said_to_have_lost_something() {
    let variant = |value: &str, text: &str| Variant {
        when: vec![When::Is {
            what: "token".to_owned(),
            value: value.to_owned(),
        }],
        text: text.to_owned(),
    };
    let message = Message {
        syntax: Syntax::Plain,
        variants: vec![
            variant("a8f3k2m9x7q1", "Signed in"),
            variant("other", "Signed out"),
        ],
    };
    let payload = alone(message);
    let when = payload.message.texts[0].when.as_ref().expect("a condition");
    assert_eq!(when.as_str(), "token=[REDACTED]");
    // A translation would be kept under `token=[REDACTED]`, which is no
    // condition of the message, so the message goes to a person.
    assert!(payload.redactions.message);
}

/// The base64 lines of a private key, each different.
fn body() -> Vec<String> {
    (0..10)
        .map(|line| format!("MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC{line}q"))
        .collect()
}

#[test]
fn a_key_that_lacks_its_beginning_or_its_end_is_not_sent_either() {
    let begin = joined("-----BEGIN PRIV<>ATE KEY-----");
    let end = joined("-----END PRIV<>ATE KEY-----");
    let call = "echo __('invoices.count');".to_owned();
    let headless = [vec!["<?php".to_owned()], body(), vec![end, call.clone()]].concat();
    let endless = [
        vec![call.clone(), begin],
        body(),
        vec![String::new(), call.clone()],
    ]
    .concat();
    for lines in [headless, endless] {
        let file = "config/keys.php";
        let count = u32::try_from(lines.len()).expect("a short file");
        for line in 1..=count {
            let mut code = scanned();
            code.usages = vec![usage("invoices.count", file, line, "__", None)];
            code.files = BTreeMap::from([(file.to_owned(), lines.join("\n"))]);
            let project = Project::with(code, MEMORY);
            for around in [0, 1, 3, 20] {
                let plan = Plan {
                    lines: around,
                    ..llm(ContextLevel::Code)
                };
                let payload = project.payload("invoices.count", &plan);
                for sent in [render::text(&payload), render::json(&payload)] {
                    for secret in body() {
                        assert!(
                            !sent.as_str().contains(&secret),
                            "line {line}, {around} each side:\n{sent}"
                        );
                    }
                }
            }
        }
    }
}
