//! Nothing unredacted reaches an engine (AGENTS.md, rule 2): a credential
//! anywhere in what context is made of is not in any rendering of it.

use reef_context::{Part, render};

use super::*;

/// The body of a private key, which is on a line of its own.
const BODY: &str = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7";

/// Every credential planted below.
fn planted() -> Vec<String> {
    vec![
        KNOWN.to_owned(),
        github(),
        aws(),
        "hunter2staging".to_owned(),
        BODY.to_owned(),
    ]
}

/// A view with a token beside the usage, and a controller with a private key
/// in it.
fn leaky_code() -> Scanned {
    let mut code = scanned();
    let view = "resources/views/invoices/index.blade.php";
    let controller = "app/Http/Controllers/InvoiceController.php";
    let leaky_view = VIEW.replace(
        "  @if ($count === 0)",
        &format!("  @php $token = '{}'; @endphp", github()),
    );
    let leaky_controller = CONTROLLER.replace(
        "        $count = Invoice::count();",
        &joined(&format!(
            "        $pem = '-----BEGIN PRIV<>ATE KEY-----\n{BODY}\n-----END PRIV<>ATE KEY-----';"
        )),
    );
    code.files.insert(view.to_owned(), leaky_view);
    code.files.insert(controller.to_owned(), leaky_controller);
    for usage in &mut code.usages {
        usage.component = Some(format!("Billing {KNOWN}"));
        usage.variables.push(format!("aws={}", aws()));
    }
    code
}

/// A memory whose translation holds the known credential and a token.
fn leaky_memory() -> String {
    format!(
        r#"{{"source":{{"one":"You have :n invoice","other":"You have :n invoices"}},"target":{{"one":"Je hebt :n factuur {KNOWN}","other":"Je hebt :n facturen {}"}},"origin":"human","at":"2026-12-01T10:00:00Z"}}"#,
        github()
    )
}

/// The fixtures, with a credential in each place context is taken from.
fn leaky() -> Project {
    let mut project = Project::with(leaky_code(), &leaky_memory());
    let entries = &mut project.english.entries;
    for entry in entries.iter_mut() {
        if entry.key.as_str() == "invoices.count" {
            entry.description = Some("Staging login: password=hunter2staging".to_owned());
        }
    }
    entries.push(entry(
        "invoices.debug",
        plain(&format!("Debug token {}", github())),
        None,
    ));
    project.dutch.entries.push(entry(
        "invoices.debug",
        plain(&format!("Debug {KNOWN}")),
        None,
    ));
    project.glossary.terms[0].note = Some(format!("Ask aws {} for more.", aws()));
    project.style.guidance = format!("Our deploy key is {KNOWN}.");
    project.style.tone = Some(format!("token={}", github()));
    project
}

/// Every text `payload` is sent as.
fn sent(payload: &Payload) -> Vec<String> {
    let mt = render::mt(payload);
    let mut sent = vec![
        render::text(payload).to_string(),
        render::json(payload).to_string(),
    ];
    sent.extend(mt.texts.iter().map(ToString::to_string));
    sent.extend(mt.context.iter().map(ToString::to_string));
    for (term, required) in &mt.glossary {
        sent.push(format!("{term} {required}"));
    }
    sent
}

#[test]
fn a_credential_in_code_comments_or_memory_never_reaches_an_engine() {
    let project = leaky();
    let material = Material {
        screens: Some(&Shots),
        ..project.material()
    };
    for plan in [
        llm(ContextLevel::Screenshots),
        Plan::preset(ContextPreset::Rich, Audience::Llm, ContextLevel::Code),
        deepl(ContextLevel::Code),
    ] {
        let payload = project.payload_with("invoices.count", &plan, &material);
        let text = render::text(&payload);
        for sent in sent(&payload) {
            for secret in planted() {
                assert!(!sent.contains(&secret), "{secret} is in:\n{sent}");
            }
        }
        if plan.audience == Audience::Llm {
            assert!(text.as_str().contains("[REDACTED]"));
        }
        assert!(!payload.redactions.message);
        assert!(payload.redactions.report.count("known:STRIPE_KEY") > 0);
    }
}

#[test]
fn what_was_redacted_is_said_and_is_where_the_credential_was() {
    let project = leaky();
    let payload = project.payload("invoices.count", &llm(ContextLevel::Code));
    let text = render::text(&payload);
    for line in [
        "Description: Staging login: password=[REDACTED]",
        "    in Billing [REDACTED], passing count, aws=[REDACTED]",
        "    7 |         $pem = '[REDACTED]",
        "    5 |   @php $token = '[REDACTED]'; @endphp",
        "  invoices.debug: \"Debug token [REDACTED]\", translated \"Debug [REDACTED]\"",
        "    [one] Je hebt :count factuur [REDACTED]",
        "Style guide:\n  Our deploy key is [REDACTED].",
    ] {
        assert!(
            text.as_str().contains(line.trim_start_matches(' ')),
            "{line}\nis not in\n{text}"
        );
    }
    let report = &payload.redactions.report;
    assert!(report.total() >= 8, "{report:?}");
    let rules: Vec<&str> = report.iter().map(|(rule, _)| rule).collect();
    assert!(rules.contains(&"known:STRIPE_KEY"), "{rules:?}");
}

#[test]
fn a_part_that_is_dropped_was_still_redacted_first() {
    let project = leaky();
    let plan = Plan {
        request: reef_context::PerRequest::Tokens(1),
        ..llm(ContextLevel::Code)
    };
    let payload = project.payload("invoices.count", &plan);
    assert!(payload.fit.dropped.contains(&Part::Snippet));
    assert!(payload.redactions.report.total() >= 8);
    for sent in sent(&payload) {
        for secret in planted() {
            assert!(!sent.contains(&secret), "{secret} is in:\n{sent}");
        }
    }
}

#[test]
fn a_credential_in_the_message_itself_is_redacted_and_said() {
    let project = Project::new();
    let leaking = entry(
        "settings.key",
        plain(&format!("Your key is {KNOWN} for :name")),
        None,
    );
    let target = locale("nl");
    let subject = Subject {
        catalog: &project.english,
        format: FormatId::LaravelPhp,
        entry: &leaking,
        target: &target,
        translations: None,
        max_length: None,
    };
    for plan in [llm(ContextLevel::Text), deepl(ContextLevel::Text)] {
        let payload = reef_context::assemble(&subject, &Material::default(), &plan, &redactor());
        assert!(payload.redactions.message);
        assert_eq!(
            payload.message.texts[0].text.as_str(),
            "Your key is [REDACTED] for :name"
        );
        for sent in sent(&payload) {
            assert!(!sent.contains(KNOWN), "{sent}");
        }
    }
    let payload = project.payload("invoices.count", &llm(ContextLevel::Text));
    assert!(!payload.redactions.message);
    assert!(payload.redactions.report.is_empty());
}
