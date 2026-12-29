//! What each level adds, and what each kind of engine is given of it.

use reef_context::{Clean, FormKind, PlaceholderKind, render};

use super::*;

fn assembled(project: &Project, entry: &Entry, target: &str, level: ContextLevel) -> Payload {
    let target = locale(target);
    let subject = Subject {
        catalog: &project.english,
        format: FormatId::LaravelPhp,
        entry,
        target: &target,
        translations: None,
        max_length: None,
    };
    reef_context::assemble(&subject, &Material::default(), &llm(level), &redactor())
}

#[test]
fn level_0_is_the_message_and_what_to_keep_in_it() {
    let project = Project::new();
    let payload = project.payload("invoices.count", &llm(ContextLevel::Text));
    assert_eq!(
        render::text(&payload).as_str(),
        "Translate from en into nl.

Message, in plain text:
  [one] You have :count invoice
  [other] You have :count invoices
Keep each of these exactly as it is written:
  :count: a value the app fills in
The translation needs a text for each plural category: one, other.
"
    );
    assert_eq!(
        render::json(&payload).as_str(),
        r#"{"level":0,"from":"en","into":"nl","message":{"syntax":"plain","texts":[{"when":"one","text":"You have :count invoice"},{"when":"other","text":"You have :count invoices"}],"placeholders":[{"written":":count","kind":"value"}],"plurals":["one","other"]}}"#
    );
    assert_eq!(payload.level, ContextLevel::Text);
    assert_eq!(payload.fit.dropped, Vec::new());
}

#[test]
fn level_1_adds_what_the_catalog_the_glossary_the_guide_and_the_memory_say() {
    let project = Project::new();
    let payload = project.payload("invoices.count", &llm(ContextLevel::Memory));
    let text = |clean: Option<&reef_context::Clean>| clean.map(ToString::to_string);
    assert_eq!(
        text(payload.key.as_ref()).as_deref(),
        Some("invoices.count")
    );
    assert_eq!(
        text(payload.file.as_ref()).as_deref(),
        Some("lang/en/invoices.php")
    );
    assert_eq!(
        text(payload.description.as_ref()).as_deref(),
        Some("Above the list of a customer's invoices.")
    );
    assert_eq!(payload.max_length, Some(60));
    assert_eq!(payload.forms.len(), 1);
    assert_eq!(payload.forms[0].by, FormKind::Plural);
    assert_eq!(payload.glossary.len(), 1, "`invoice`, and not `invoices`");
    assert_eq!(payload.glossary[0].source.as_str(), "invoice");
    let style = payload.style.as_ref().expect("the guide");
    assert_eq!(style.rules.len(), 1);
    let scores: Vec<u8> = payload.memory.iter().map(|it| it.score).collect();
    assert_eq!(scores, [99, 97]);
    assert_eq!(payload.usages, Vec::new());
    assert_eq!(payload.neighbours, Vec::new());
}

#[test]
fn level_2_adds_the_code_and_the_messages_beside_it() {
    let project = Project::new();
    let payload = project.payload("invoices.count", &llm(ContextLevel::Code));
    let places: Vec<(&str, u32, Option<u32>)> = payload
        .usages
        .iter()
        .map(|place| {
            let from = place.snippet.as_ref().map(|snippet| snippet.from);
            (place.file.as_str(), place.line, from)
        })
        .collect();
    assert_eq!(
        places,
        [
            ("app/Http/Controllers/InvoiceController.php", 8, Some(5)),
            ("resources/views/invoices/index.blade.php", 4, Some(1)),
        ]
    );
    let neighbours: Vec<(&str, Option<&str>)> = payload
        .neighbours
        .iter()
        .map(|other| {
            let translation = other.translation.as_ref().map(Clean::as_str);
            (other.key.as_str(), translation)
        })
        .collect();
    assert_eq!(
        neighbours,
        [
            ("invoices.title", Some("Facturen")),
            ("invoices.empty", Some("Nog geen facturen.")),
            ("invoices.pay", None),
            ("invoices.paid", None),
        ],
        "the view's first, then the catalog's"
    );
    assert_eq!(payload.screenshot, None);
}

#[test]
fn level_3_adds_the_screenshot() {
    let project = Project::new();
    let material = Material {
        screens: Some(&Shots),
        ..project.material()
    };
    let shot = |key: &str, level| {
        let payload = project.payload_with(key, &llm(level), &material);
        payload
            .screenshot
            .map(|shot| (shot.digest.to_string(), shot.media_type.to_string()))
    };
    assert_eq!(
        shot("invoices.count", ContextLevel::Screenshots),
        Some(("sha256:5e1f".to_owned(), "image/png".to_owned()))
    );
    assert_eq!(shot("invoices.count", ContextLevel::Code), None);
    assert_eq!(shot("invoices.title", ContextLevel::Screenshots), None);
    // Its bytes go with it, and a log is told no more than how many.
    let plan = llm(ContextLevel::Screenshots);
    let payload = project.payload_with("invoices.count", &plan, &material);
    let picture = payload.screenshot.unwrap().bytes.unwrap();
    assert_eq!(picture.bytes(), [137, 80]);
    assert_eq!(format!("{picture:?}"), "Picture(2 bytes)");
    let without = project.payload("invoices.count", &llm(ContextLevel::Screenshots));
    assert_eq!(without.screenshot, None);
}

#[test]
fn neighbours_usages_and_lines_are_as_many_as_the_plan_says() {
    let project = Project::new();
    let plan = Plan {
        neighbours: 1,
        lines: 0,
        usages: 1,
        ..llm(ContextLevel::Code)
    };
    let payload = project.payload("invoices.count", &plan);
    assert_eq!(payload.neighbours.len(), 1);
    assert_eq!(payload.usages.len(), 1);
    assert_eq!(payload.usages[0].snippet, None);
}

#[test]
fn without_material_there_is_the_message_and_its_catalog() {
    let project = Project::new();
    let payload = project.payload_with(
        "invoices.paid",
        &llm(ContextLevel::Screenshots),
        &Material::default(),
    );
    assert_eq!(payload.glossary, Vec::new());
    assert_eq!(payload.style, None);
    assert_eq!(payload.memory, Vec::new());
    assert_eq!(payload.usages, Vec::new());
    let keys: Vec<&str> = payload
        .neighbours
        .iter()
        .map(|other| other.key.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "invoices.pay",
            "invoices.empty",
            "invoices.count",
            "invoices.title"
        ],
        "the nearest first, the one after before the one before"
    );
}

#[test]
fn a_message_that_is_not_in_its_catalog_has_no_neighbours() {
    let project = Project::new();
    let elsewhere = entry("billing.total", plain("Total"), None);
    let payload = assembled(&project, &elsewhere, "nl", ContextLevel::Code);
    assert_eq!(payload.neighbours, Vec::new());
    assert_eq!(payload.max_length, None);
}

#[test]
fn a_usage_in_a_file_that_was_not_read_has_no_snippet() {
    let mut code = scanned();
    code.files.clear();
    let project = Project::with(code, MEMORY);
    let payload = project.payload("invoices.count", &llm(ContextLevel::Code));
    assert_eq!(payload.usages.len(), 2);
    assert!(payload.usages.iter().all(|place| place.snippet.is_none()));
}

#[test]
fn an_icu_message_says_what_it_chooses_by_and_what_its_arguments_are() {
    let project = Project::new();
    let message = Message::new(
        Syntax::Icu,
        "{count, plural, one {# file} other {# files}} for {gender, select, male {him} female {her} other {them}}, \
         {place, selectordinal, one {#st} other {#th}} on {day, date} <b>{name}</b>",
    );
    let icu = entry("files", message, None);
    let payload = assembled(&project, &icu, "pl", ContextLevel::Memory);
    let forms: Vec<(Option<&str>, FormKind, Vec<&str>)> = payload
        .forms
        .iter()
        .map(|form| {
            let values = form.values.iter().map(Clean::as_str).collect();
            (form.argument.as_ref().map(Clean::as_str), form.by, values)
        })
        .collect();
    assert_eq!(
        forms,
        [
            (Some("count"), FormKind::Plural, vec!["one", "other"]),
            (
                Some("gender"),
                FormKind::Select,
                vec!["male", "female", "other"]
            ),
            (Some("place"), FormKind::Ordinal, vec!["one", "other"]),
        ]
    );
    assert_eq!(payload.message.plurals, ["one", "few", "many", "other"]);
    assert_eq!(payload.message.ordinals, ["other"]);
    let placeholders: Vec<(&str, PlaceholderKind, &[&str])> = payload
        .message
        .placeholders
        .iter()
        .map(|it| (it.written.as_str(), it.kind, it.takes.as_slice()))
        .collect();
    assert_eq!(
        placeholders,
        [
            ("count", PlaceholderKind::Value, &["number"][..]),
            ("gender", PlaceholderKind::Value, &["text"][..]),
            ("place", PlaceholderKind::Value, &["number"][..]),
            ("day", PlaceholderKind::Value, &["date_time"][..]),
            ("<b>", PlaceholderKind::Tag, &[][..]),
            ("name", PlaceholderKind::Value, &[][..]),
            ("</b>", PlaceholderKind::Tag, &[][..]),
        ]
    );
    let text = render::text(&payload);
    assert!(text.as_str().contains(
        "  count: a value the app fills in, a number\n  gender: a value the app fills in, a text\n"
    ));
    assert!(
        text.as_str()
            .contains("  count, by plural category: one, other\n")
    );
}

#[test]
fn the_conditions_of_a_catalog_are_forms_too() {
    let project = Project::new();
    let variant = |when: Vec<When>, text: &str| Variant {
        when,
        text: text.to_owned(),
    };
    let device = |value: &str| When::Is {
        what: "device".to_owned(),
        value: value.to_owned(),
    };
    let count = |from, to| When::Count { from, to };
    let message = Message {
        syntax: Syntax::Plain,
        variants: vec![
            variant(vec![count(Some(0), Some(0))], "None"),
            variant(vec![count(Some(2), None)], "Many"),
            variant(vec![When::Ordinal("two".to_owned()), device("mac")], "2nd"),
            variant(vec![device("iphone")], "Tap"),
        ],
    };
    let counted = entry("counted", message, None);
    let payload = assembled(&project, &counted, "en", ContextLevel::Memory);
    let when: Vec<Option<&str>> = payload
        .message
        .texts
        .iter()
        .map(|text| text.when.as_ref().map(Clean::as_str))
        .collect();
    assert_eq!(
        when,
        [
            Some("=0"),
            Some("2..*"),
            Some("ordinal:two&device=mac"),
            Some("device=iphone")
        ]
    );
    let forms: Vec<(FormKind, usize)> = payload
        .forms
        .iter()
        .map(|form| (form.by, form.values.len()))
        .collect();
    assert_eq!(
        forms,
        [
            (FormKind::Count, 2),
            (FormKind::Ordinal, 1),
            (FormKind::Select, 2)
        ]
    );
    assert_eq!(payload.message.ordinals, ["one", "two", "few", "other"]);
    assert_eq!(payload.message.plurals, Vec::<&str>::new());
    let text = render::text(&payload);
    assert!(text.as_str().contains("  by count: =0, 2..*\n"));
    assert!(text.as_str().contains("  device, by value: mac, iphone\n"));
    assert!(
        text.as_str()
            .contains("ordinal category: one, two, few, other.\n")
    );
}

#[test]
fn a_messageformat_2_text_and_one_that_does_not_read() {
    let project = Project::new();
    let forms = |message: Message| {
        let read = entry("read", message, None);
        let payload = assembled(&project, &read, "nl", ContextLevel::Memory);
        let forms = payload.forms.iter();
        forms
            .map(|form| (form.argument.as_ref().map(ToString::to_string), form.by))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        forms(Message::new(
            Syntax::Mf2,
            ".input {$n :number select=exact}\n.match $n\n1 {{one}}\n* {{{$n} more}}"
        )),
        [(Some("n".to_owned()), FormKind::Count)]
    );
    assert_eq!(
        forms(Message::new(
            Syntax::Mf2,
            ".local $x = {|a| :string}\n.match $x\na {{A}}\n* {{B}}"
        )),
        [(Some("x".to_owned()), FormKind::Select)]
    );
    assert_eq!(
        forms(Message::new(Syntax::Icu, "{count, plural, one {")),
        []
    );
}

#[test]
fn a_translation_api_is_given_what_it_takes_and_nothing_else() {
    let project = Project::new();
    let payload = project.payload("invoices.count", &deepl(ContextLevel::Code));
    assert!(payload.key.is_some());
    assert!(payload.description.is_some());
    assert_eq!(payload.glossary.len(), 1);
    let style = payload.style.as_ref().expect("the formality");
    assert_eq!(
        (&style.tone, style.rules.len(), &style.guidance),
        (&None, 0, &None)
    );
    assert_eq!(payload.neighbours.len(), 4);
    assert_eq!(payload.file, None);
    assert_eq!(payload.max_length, None);
    assert_eq!(payload.forms, Vec::new());
    assert_eq!(payload.memory, Vec::new());
    assert_eq!(payload.usages, Vec::new());
    let google = Audience::Mt(Takes {
        glossary: true,
        ..Takes::default()
    });
    let plan = Plan::preset(ContextPreset::Standard, google, ContextLevel::Screenshots);
    let payload = project.payload("invoices.count", &plan);
    assert_eq!(payload.glossary.len(), 1);
    assert_eq!((&payload.key, &payload.style), (&None, &None));
    assert_eq!(payload.neighbours, Vec::new());
    let libre = Audience::Mt(Takes::default());
    let plan = Plan::preset(ContextPreset::Standard, libre, ContextLevel::Code);
    let payload = project.payload("invoices.count", &plan);
    assert_eq!(payload.glossary, Vec::new());
    assert_eq!(render::mt(&payload).context, None);
}

#[test]
fn a_term_in_several_texts_is_there_once() {
    let project = Project::new();
    let twice = entry("twice", plurals("One invoice", "Each invoice"), None);
    let target = locale("nl");
    let subject = Subject {
        catalog: &project.english,
        format: FormatId::LaravelPhp,
        entry: &twice,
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
    assert_eq!(payload.glossary.len(), 1);
}

#[test]
fn the_messages_around_one_come_nearest_first() {
    let project = Project::new();
    let payload = project.payload_with(
        "invoices.empty",
        &llm(ContextLevel::Code),
        &Material::default(),
    );
    let neighbours = payload.neighbours.iter();
    let keys: Vec<&str> = neighbours.map(|other| other.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "invoices.pay",
            "invoices.count",
            "invoices.paid",
            "invoices.title"
        ],
        "of two as near, the one after it is first"
    );
}

#[test]
fn there_are_as_many_suggestions_as_the_plan_says() {
    let line = |other: &str| {
        format!(
            r#"{{"source":{{"one":"You have :n invoice","other":"{other}"}},"target":{{"one":"Je hebt :n factuur","other":"{other} (nl)"}},"origin":"human","at":"2026-12-01T10:00:00Z"}}"#
        )
    };
    let remembered = [
        "You have :n invoices",
        "You have :n invoices.",
        "You have :n invoices!",
        "You have :n invoices?",
        "You have :n invoices;",
    ];
    let memory = remembered.map(line).join("\n") + "\n";
    let project = Project::with(scanned(), &memory);
    let suggested = |suggestions| {
        let plan = Plan {
            suggestions,
            ..llm(ContextLevel::Memory)
        };
        project.payload("invoices.count", &plan).memory.len()
    };
    assert_eq!([1, 2, 5].map(suggested), [1, 2, 5]);
}

#[test]
fn a_scan_answers_the_keys_of_one_file_from_its_top() {
    let keys = |file: &str| {
        let found = scanned().keys_in(file);
        let found = found.iter().map(|key| key.as_str().to_owned());
        found.collect::<Vec<_>>()
    };
    assert_eq!(
        keys("resources/views/invoices/index.blade.php"),
        [
            "app.name",
            "invoices.title",
            "invoices.count",
            "invoices.empty"
        ]
    );
    assert_eq!(
        keys("app/Http/Controllers/InvoiceController.php"),
        ["invoices.count"]
    );
    assert_eq!(keys("routes/web.php"), Vec::<String>::new());
}

#[test]
fn a_plural_of_laravel_is_asked_for_by_the_places_laravel_shows() {
    let project = Project::new();
    let count = entry("count", plurals(":count file", ":count files"), None);
    let asked = |target: &str| assembled(&project, &count, target, ContextLevel::Text);
    // Laravel shows a Polish text by three places, and a Czech one by
    // `one`, `few` and `other`, where CLDR names four.
    assert_eq!(asked("pl").message.plurals, ["one", "few", "many"]);
    assert_eq!(asked("cs").message.plurals, ["one", "few", "other"]);
    let plain = entry("plain", Message::new(Syntax::Plain, "A file"), None);
    let plain = assembled(&project, &plain, "pl", ContextLevel::Text);
    assert_eq!(plain.message.plurals, Vec::<&str>::new());
}
