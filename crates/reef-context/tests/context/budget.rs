//! What one request may carry, and the order context is dropped in to fit.

use reef_context::{Part, PerRequest, render};

use super::*;

/// Every part of level 3, for a language model with `request`.
fn within(project: &Project, request: PerRequest) -> Payload {
    let material = Material {
        screens: Some(&Shots),
        ..project.material()
    };
    let plan = Plan {
        request,
        ..llm(ContextLevel::Screenshots)
    };
    project.payload_with("invoices.count", &plan, &material)
}

#[test]
fn a_payload_within_its_budget_keeps_everything() {
    let payload = within(&Project::new(), PerRequest::Tokens(4_000));
    assert_eq!(payload.fit.dropped, Vec::new());
    assert!(!payload.fit.over());
    assert_eq!(payload.fit.request, PerRequest::Tokens(4_000));
    assert!(payload.fit.size > 400, "{}", payload.fit.size);
}

#[test]
fn context_is_dropped_lowest_value_first() {
    use Part::{File, Guidance, Neighbour, Rule, Snippet, Suggestion, Tone, Usage};
    let payload = within(&Project::new(), PerRequest::Tokens(1));
    assert_eq!(
        payload.fit.dropped,
        [
            Neighbour, Neighbour, Neighbour, Neighbour, Snippet, Snippet, Guidance, Suggestion,
            Suggestion, Rule, Usage, Usage, Tone, File
        ]
    );
    assert!(payload.fit.over(), "the message alone is more than a token");
    assert!(payload.key.is_some());
    assert!(payload.description.is_some());
    assert_eq!(payload.max_length, Some(60));
    assert_eq!(payload.forms.len(), 1);
    assert_eq!(payload.glossary.len(), 1);
    assert!(payload.style.is_some(), "the formality stays");
    assert!(
        payload.screenshot.is_some(),
        "an image is not counted as text"
    );
    let text = render::text(&payload);
    assert!(
        text.as_str()
            .ends_with("Formality: informal\n\nScreenshot: sha256:5e1f (image/png)\n")
    );
}

#[test]
fn just_enough_drops_just_enough() {
    let project = Project::new();
    let full = within(&project, PerRequest::Tokens(u32::MAX));
    let mut sizes = Vec::new();
    for keep in 0..=full.neighbours.len() {
        let plan = Plan {
            neighbours: keep,
            ..llm(ContextLevel::Screenshots)
        };
        let material = Material {
            screens: Some(&Shots),
            ..project.material()
        };
        let fewer = project.payload_with("invoices.count", &plan, &material);
        sizes.push(fewer.fit.size);
    }
    for (keep, size) in sizes.iter().enumerate() {
        let payload = within(&project, PerRequest::Tokens(*size));
        assert_eq!(payload.fit.size, *size);
        assert_eq!(
            payload.fit.dropped,
            vec![Part::Neighbour; full.neighbours.len() - keep],
            "a budget of {size} tokens"
        );
        assert_eq!(payload.neighbours, full.neighbours[..keep]);
    }
}

#[test]
fn a_budget_in_characters_counts_the_longer_rendering() {
    let project = Project::new();
    let payload = within(&project, PerRequest::Chars(u32::MAX));
    let text = render::text(&payload).as_str().chars().count();
    let json = render::json(&payload).as_str().chars().count();
    assert_eq!(payload.fit.size as usize, text.max(json));
}

#[test]
fn a_translation_api_is_weighed_by_its_texts_and_its_context() {
    let project = Project::new();
    let payload = project.payload("invoices.count", &deepl(ContextLevel::Code));
    let sent = render::mt(&payload);
    let context = sent.context.as_ref().expect("a context").as_str();
    let texts: usize = sent.texts.iter().map(|text| text.as_str().len()).sum();
    assert_eq!(payload.fit.size as usize, texts + context.len());
    assert_eq!(payload.fit.request, PerRequest::Chars(2_000));
    let plan = Plan {
        request: PerRequest::Chars(140),
        ..deepl(ContextLevel::Code)
    };
    let payload = project.payload("invoices.count", &plan);
    assert_eq!(payload.fit.dropped, [Part::Neighbour, Part::Neighbour]);
    assert!(payload.fit.size <= 140);
    let plan = Plan {
        request: PerRequest::Tokens(1),
        ..deepl(ContextLevel::Code)
    };
    let payload = project.payload("invoices.count", &plan);
    assert_eq!(payload.fit.dropped, [Part::Neighbour; 4]);
    assert!(payload.fit.over());
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let first = Project::new();
    let mut code = scanned();
    code.usages.reverse();
    let second = Project::with(code, MEMORY);
    let plan = llm(ContextLevel::Code);
    let one = first.payload("invoices.count", &plan);
    let other = second.payload("invoices.count", &plan);
    assert_eq!(render::json(&one), render::json(&other));
    assert_eq!(render::text(&one), render::text(&other));
    assert_eq!(render::mt(&one), render::mt(&other));
    assert_eq!(one.hash(), other.hash());
    assert_eq!(one.hash().len(), 64);
    assert!(one.hash().chars().all(|digit| digit.is_ascii_hexdigit()));
    let tight = Plan {
        request: PerRequest::Tokens(300),
        ..plan
    };
    let dropped = first.payload("invoices.count", &tight);
    assert_eq!(dropped, second.payload("invoices.count", &tight));
    assert_ne!(dropped.hash(), one.hash(), "what is dropped is not sent");
    let level = first.payload("invoices.count", &llm(ContextLevel::Memory));
    assert_ne!(level.hash(), one.hash());
}

#[test]
fn the_hash_of_a_payload_stays_the_same_between_versions() {
    let project = Project::new();
    let payload = project.payload("invoices.count", &llm(ContextLevel::Text));
    assert_eq!(
        payload.hash(),
        "0c1e1e4c31c7062896ed1b4adc724cd03f8ae18cdba815363efa3edfbe386c50"
    );
}

#[test]
fn a_payload_of_exactly_its_budget_is_not_over_it() {
    let project = Project::new();
    let of = |request| {
        let plan = Plan {
            request,
            ..llm(ContextLevel::Text)
        };
        project.payload("invoices.count", &plan).fit
    };
    let size = of(PerRequest::Tokens(u32::MAX)).size;
    assert!(!of(PerRequest::Tokens(size)).over());
    assert!(of(PerRequest::Tokens(size - 1)).over());
}
