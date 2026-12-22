//! A payload written out for a language model, as text and as JSON, and for
//! a translation API.

use reef_context::{Clean, Rendered, render};
use reef_memory::Formality;

use super::*;

fn everything(project: &Project) -> Payload {
    let material = Material {
        screens: Some(&Shots),
        ..project.material()
    };
    project.payload_with("invoices.count", &llm(ContextLevel::Screenshots), &material)
}

#[test]
fn as_text_for_a_language_model() {
    let payload = everything(&Project::new());
    assert_eq!(
        render::text(&payload).as_str(),
        r#"Translate from en into nl.

Message, in plain text:
  [one] You have :count invoice
  [other] You have :count invoices
Keep each of these exactly as it is written:
  :count: a value the app fills in
The translation needs a text for each plural category: one, other.

Key: invoices.count
File: lang/en/invoices.php
Description: Above the list of a customer's invoices.
Length: at most 60 characters

What the message chooses by:
  by plural category: one, other

Glossary:
  "invoice": write "factuur", never "rekening" (What a customer pays. Never nota.)

Formality: informal
Tone: friendly and short
Rules:
  avoid "Klik hier", prefer a link that says where it leads (Screen readers list links by their text.)
Style guide:
  We write the way we speak to a friend.

Earlier translations of texts like it:
  99% alike:
    [one] You have :n invoice
    [other] You have :n invoices
    translated as:
    [one] Je hebt :count factuur
    [other] Je hebt :count facturen
  97% alike:
    [one] You have :count invoices
    [other] You have :count invoices
    translated as:
    [one] U heeft :count facturen
    [other] U heeft :count facturen

Where the code uses it:
  app/Http/Controllers/InvoiceController.php:8, by trans_choice, in InvoiceController::index, passing count
     5 |     public function index()
     6 |     {
     7 |         $count = Invoice::count();
     8 |         return trans_choice('invoices.count', $count);
     9 |     }
    10 | }
  resources/views/invoices/index.blade.php:4, by trans_choice, in invoices.index, passing count
    1 | @extends('layouts.app')
    2 | @section('content')
    3 |   <h1>{{ __('invoices.title') }}</h1>
    4 |   <p>{{ trans_choice('invoices.count', $count, ['count' => $count]) }}</p>
    5 |   @if ($count === 0)
    6 |     <p>{{ __('invoices.empty') }}</p>
    7 |   @endif

Messages beside it:
  invoices.title: "Invoices", translated "Facturen"
  invoices.empty: "No invoices yet.", translated "Nog geen facturen."
  invoices.pay: "Pay <b>now</b>"
  invoices.paid: "Paid on :date"

Screenshot: sha256:5e1f (image/png)
"#
    );
}

#[test]
fn as_json_for_a_language_model() {
    let payload = everything(&Project::new());
    let rendered = render::json(&payload);
    let json: serde_json::Value = serde_json::from_str(rendered.as_str()).expect("JSON");
    let mut fields: Vec<&str> = json
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    let at = |field: &str| rendered.as_str().find(&format!("\"{field}\":"));
    fields.sort_by_key(|field| at(field));
    assert_eq!(
        fields,
        [
            "level",
            "from",
            "into",
            "message",
            "key",
            "file",
            "description",
            "max_length",
            "forms",
            "glossary",
            "style",
            "memory",
            "usages",
            "neighbours",
            "screenshot"
        ],
        "in the order of the payload's fields"
    );
    assert_eq!(json["level"], 3);
    assert_eq!(
        json["glossary"],
        serde_json::json!([{
            "source": "invoice",
            "use": "factuur",
            "forbid": ["rekening"],
            "note": "What a customer pays.",
            "locale_note": "Never nota."
        }])
    );
    assert_eq!(
        json["usages"][1],
        serde_json::json!({
            "file": "resources/views/invoices/index.blade.php",
            "line": 4,
            "call": "trans_choice",
            "component": "invoices.index",
            "variables": ["count"],
            "snippet": {
                "from": 1,
                "code": "@extends('layouts.app')\n@section('content')\n  <h1>{{ __('invoices.title') }}</h1>\n  <p>{{ trans_choice('invoices.count', $count, ['count' => $count]) }}</p>\n  @if ($count === 0)\n    <p>{{ __('invoices.empty') }}</p>\n  @endif"
            }
        })
    );
    assert_eq!(
        json["memory"][0]["translation"][0],
        serde_json::json!({"when": "one", "text": "Je hebt :count factuur"})
    );
    assert_eq!(
        json["neighbours"][3],
        serde_json::json!({"key": "invoices.paid", "source": "Paid on :date"})
    );
}

#[test]
fn for_a_translation_api() {
    let project = Project::new();
    let payload = project.payload("invoices.count", &deepl(ContextLevel::Code));
    let sent = render::mt(&payload);
    let texts: Vec<&str> = sent.texts.iter().map(Clean::as_str).collect();
    assert_eq!(
        texts,
        ["You have :count invoice", "You have :count invoices"]
    );
    assert_eq!(
        sent.context.as_ref().map(Rendered::as_str),
        Some(
            "Above the list of a customer's invoices.\nKey: invoices.count\nInvoices\nNo invoices yet.\nPay <b>now</b>\nPaid on :date"
        )
    );
    let glossary: Vec<(&str, &str)> = sent
        .glossary
        .iter()
        .map(|(term, required)| (term.as_str(), required.as_str()))
        .collect();
    assert_eq!(glossary, [("invoice", "factuur")]);
    assert_eq!(sent.formality, Some(Formality::Informal));
    let level = project.payload("invoices.count", &deepl(ContextLevel::Text));
    let sent = render::mt(&level);
    assert_eq!(
        (sent.context, sent.glossary.len(), sent.formality),
        (None, 0, None)
    );
}

#[test]
fn a_kept_term_a_bare_rule_and_another_formality() {
    let mut project = Project::new();
    project.style.formality = Formality::Formal;
    project.style.rules[0].prefer = None;
    project.style.rules[0].note = None;
    project.style.guidance = "  \n".to_owned();
    project.style.tone = None;
    let product = entry("brand", plain("Beatrax"), None);
    let target = locale("nl");
    let subject = Subject {
        catalog: &project.english,
        format: FormatId::LaravelPhp,
        entry: &product,
        target: &target,
        translations: None,
        max_length: None,
    };
    let payload = reef_context::assemble(
        &subject,
        &project.material(),
        &llm(ContextLevel::Memory),
        &redactor(),
    );
    let text = render::text(&payload);
    assert!(
        text.as_str().ends_with(
            "Glossary:\n  \"Beatrax\": keep it as it is\n\nFormality: formal\nRules:\n  avoid \"Klik hier\"\n"
        ),
        "{text}"
    );
    assert!(
        text.as_str()
            .contains("Message, in plain text:\n  Beatrax\n")
    );
    let json = render::json(&payload);
    assert!(
        json.as_str()
            .contains(r#""glossary":[{"source":"Beatrax","keep":true}]"#)
    );
    assert!(
        json.as_str()
            .contains(r#""style":{"formality":"formal","rules":[{"avoid":"Klik hier"}]}"#)
    );
    let sent = render::mt(&payload);
    let glossary: Vec<(String, String)> = sent
        .glossary
        .iter()
        .map(|(term, required)| (term.to_string(), required.to_string()))
        .collect();
    assert_eq!(glossary, [("Beatrax".to_owned(), "Beatrax".to_owned())]);
    assert_eq!(sent.formality, Some(Formality::Formal));
    project.style.formality = Formality::Any;
    let payload = reef_context::assemble(
        &subject,
        &project.material(),
        &deepl(ContextLevel::Memory),
        &redactor(),
    );
    assert!(
        render::json(&payload)
            .as_str()
            .contains(r#""style":{"formality":"any"}"#)
    );
    assert_eq!(render::mt(&payload).formality, None);
}

#[test]
fn a_term_with_nothing_required_and_each_syntax() {
    let project = Project::new();
    let target = locale("de");
    let said = |message: Message| {
        let invoice = entry("invoice", message, None);
        let subject = Subject {
            catalog: &project.english,
            format: FormatId::LaravelPhp,
            entry: &invoice,
            target: &target,
            translations: None,
            max_length: None,
        };
        let payload = reef_context::assemble(
            &subject,
            &project.material(),
            &llm(ContextLevel::Memory),
            &redactor(),
        );
        assert_eq!(render::mt(&payload).glossary, Vec::new());
        render::text(&payload).to_string()
    };
    let icu = said(Message::new(Syntax::Icu, "One invoice"));
    assert!(icu.contains("Message, in ICU MessageFormat:\n"));
    assert!(icu.contains("Glossary:\n  \"invoice\":  (What a customer pays.)\n"));
    let mf2 = said(Message::new(Syntax::Mf2, "One invoice"));
    assert!(mf2.contains("Message, in MessageFormat 2:\n"));
}

#[test]
fn a_text_of_several_lines_is_indented_alike() {
    let project = Project::new();
    let lines = entry("lines", plain("First\nSecond"), Some("One\nTwo"));
    let target = locale("nl");
    let subject = Subject {
        catalog: &project.english,
        format: FormatId::LaravelPhp,
        entry: &lines,
        target: &target,
        translations: None,
        max_length: None,
    };
    let payload = reef_context::assemble(
        &subject,
        &Material::default(),
        &llm(ContextLevel::Memory),
        &redactor(),
    );
    assert_eq!(
        render::text(&payload).as_str(),
        "Translate from en into nl.\n\nMessage, in plain text:\n  First\n  Second\n\nKey: lines\nFile: lang/en/invoices.php\nDescription: One\nTwo\n"
    );
    assert_eq!(payload.clone(), payload);
    assert!(format!("{payload:?}").contains("Clean(\"First\\nSecond\")"));
}
