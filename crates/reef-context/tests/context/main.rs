//! Context, as an engine meets it: assembled from fixtures of a small Laravel
//! app, with a scan result standing in for `reef-scan`.

#![cfg(test)]

mod budget;
mod levels;
mod plan;
mod redaction;
mod render;
mod shapes;
mod window;

use std::collections::BTreeMap;

use lunarlight_redact::Redactor;
use lunarlight_secret::Secret;
use reef_config::Config;
use reef_context::{
    Audience, Code, ContextPreset, Material, Payload, Plan, Scanned, Screens, Screenshot, Subject,
    Takes,
};
use reef_memory::{Glossary, Memory, StyleGuide};
use reef_model::{
    Catalog, ContextLevel, Entry, FormatId, Key, Locale, Message, Syntax, Usage, Variant, When,
};

/// A credential this process holds, which the redactor is told of.
const KNOWN: &str = "horse-battery-staple-41";

/// `text` without its seams. A credential's shape is written with `<>` in it,
/// so that a scanner of the repository does not take the test for a leak.
fn joined(text: &str) -> String {
    text.replace("<>", "")
}

/// A token with GitHub's shape.
fn github() -> String {
    joined("gh<>p_9fJ2kLm4Np6Qr8St0Uv2Wx4Yz6Ab8Cd0Ef2G")
}

/// A key with AWS's shape.
fn aws() -> String {
    joined("AK<>IAQ3EGRL7XJ5MZ2WNB")
}

fn locale(tag: &str) -> Locale {
    tag.parse().expect("a language tag")
}

fn plain(text: &str) -> Message {
    Message::new(Syntax::Plain, text)
}

fn entry(key: &str, message: Message, description: Option<&str>) -> Entry {
    Entry {
        key: Key::new(key),
        message,
        description: description.map(str::to_owned),
        state: None,
        references: Vec::new(),
    }
}

fn plurals(one: &str, other: &str) -> Message {
    let variant = |category: &str, text: &str| Variant {
        when: vec![When::Plural(category.to_owned())],
        text: text.to_owned(),
    };
    Message {
        syntax: Syntax::Plain,
        variants: vec![variant("one", one), variant("other", other)],
    }
}

/// `lang/en/invoices.php`.
fn english() -> Catalog {
    Catalog {
        path: "lang/en/invoices.php".to_owned(),
        locale: locale("en"),
        namespace: Some("invoices".to_owned()),
        entries: vec![
            entry("invoices.title", plain("Invoices"), None),
            entry(
                "invoices.count",
                plurals("You have :count invoice", "You have :count invoices"),
                Some("Above the list of a customer's invoices."),
            ),
            entry("invoices.empty", plain("No invoices yet."), None),
            entry("invoices.pay", plain("Pay <b>now</b>"), None),
            entry("invoices.paid", plain("Paid on :date"), None),
        ],
    }
}

/// `lang/nl/invoices.php`.
fn dutch() -> Catalog {
    Catalog {
        path: "lang/nl/invoices.php".to_owned(),
        locale: locale("nl"),
        namespace: Some("invoices".to_owned()),
        entries: vec![
            entry("invoices.title", plain("Facturen"), None),
            entry("invoices.empty", plain("Nog geen facturen."), None),
        ],
    }
}

const GLOSSARY: &str = r#"
[[term]]
source = "invoice"
note = "What a customer pays."
locale.nl = { use = "factuur", forbid = ["rekening"], note = "Never nota." }

[[term]]
source = "Beatrax"
keep = true
"#;

const STYLE: &str = "+++
formality = \"informal\"
tone = \"friendly and short\"

[[rule]]
avoid = \"Klik hier\"
prefer = \"a link that says where it leads\"
note = \"Screen readers list links by their text.\"
+++

We write the way we speak to a friend.
";

const MEMORY: &str = r#"{"source":{"one":"You have :n invoice","other":"You have :n invoices"},"target":{"one":"Je hebt :n factuur","other":"Je hebt :n facturen"},"origin":"human","at":"2026-12-01T10:00:00Z"}
{"source":{"one":"You have :count invoices","other":"You have :count invoices"},"target":{"one":"U heeft :count facturen","other":"U heeft :count facturen"},"origin":"engine:deepl","at":"2026-12-02T10:00:00Z"}
"#;

const VIEW: &str = "@extends('layouts.app')
@section('content')
  <h1>{{ __('invoices.title') }}</h1>
  <p>{{ trans_choice('invoices.count', $count, ['count' => $count]) }}</p>
  @if ($count === 0)
    <p>{{ __('invoices.empty') }}</p>
  @endif
@endsection
";

const CONTROLLER: &str = "<?php

class InvoiceController
{
    public function index()
    {
        $count = Invoice::count();
        return trans_choice('invoices.count', $count);
    }
}
";

fn usage(key: &str, file: &str, line: u32, call: &str, component: Option<&str>) -> Usage {
    Usage {
        key: Key::new(key),
        file: file.to_owned(),
        line,
        call: call.to_owned(),
        component: component.map(str::to_owned),
        variables: vec!["count".to_owned()],
    }
}

/// What a scan of the app would find. The controller's usage comes first, as
/// a scan may well list it, and is shown second, after the view's. The view
/// also uses a key of another catalog, which is no neighbour.
fn scanned() -> Scanned {
    let view = "resources/views/invoices/index.blade.php";
    let controller = "app/Http/Controllers/InvoiceController.php";
    Scanned {
        usages: vec![
            usage(
                "invoices.count",
                controller,
                8,
                "trans_choice",
                Some("InvoiceController::index"),
            ),
            usage("invoices.empty", view, 6, "__", None),
            usage(
                "invoices.count",
                view,
                4,
                "trans_choice",
                Some("invoices.index"),
            ),
            usage("invoices.title", view, 3, "__", None),
            usage("app.name", view, 1, "config", None),
        ],
        files: BTreeMap::from([
            (view.to_owned(), VIEW.to_owned()),
            (controller.to_owned(), CONTROLLER.to_owned()),
        ]),
    }
}

/// Everything the project knows, read from the fixtures.
struct Project {
    english: Catalog,
    dutch: Catalog,
    glossary: Glossary,
    style: StyleGuide,
    memory: Memory,
    code: Scanned,
}

impl Project {
    fn new() -> Self {
        Self::with(scanned(), MEMORY)
    }

    fn with(code: Scanned, memory: &str) -> Self {
        Self {
            english: english(),
            dutch: dutch(),
            glossary: Glossary::read("glossary.toml", GLOSSARY).expect("the glossary"),
            style: StyleGuide::read(&locale("nl"), "nl.md", STYLE).expect("the guide"),
            memory: Memory::read(locale("en"), locale("nl"), "en-nl.jsonl", memory)
                .expect("the memory"),
            code,
        }
    }

    fn entry(&self, key: &str) -> &Entry {
        let entries = &self.english.entries;
        let found = entries.iter().find(|entry| entry.key.as_str() == key);
        found.expect("the key is in the catalog")
    }

    fn material(&self) -> Material<'_> {
        Material {
            glossary: Some(&self.glossary),
            style: Some(&self.style),
            memory: Some(&self.memory),
            code: Some(&self.code as &dyn Code),
            screens: None,
        }
    }

    /// The payload for `key` into Dutch, with everything the project knows.
    fn payload(&self, key: &str, plan: &Plan) -> Payload {
        self.payload_with(key, plan, &self.material())
    }

    fn payload_with(&self, key: &str, plan: &Plan, material: &Material<'_>) -> Payload {
        let target = locale("nl");
        let subject = Subject {
            catalog: &self.english,
            format: FormatId::LaravelPhp,
            entry: self.entry(key),
            target: &target,
            translations: Some(&self.dutch),
            max_length: Some(60),
        };
        reef_context::assemble(&subject, material, plan, &redactor())
    }
}

/// The redactor a run makes: everything that ships, and the credential this
/// process holds.
fn redactor() -> Redactor {
    Redactor::builder()
        .known(vec![Secret::named("STRIPE_KEY", KNOWN)])
        .build()
        .expect("the rules that ship")
}

/// The standard plan for a language model at `level`, with room for
/// everything.
fn llm(level: ContextLevel) -> Plan {
    Plan::preset(ContextPreset::Standard, Audience::Llm, level)
}

/// The plan for `DeepL` at `level`.
fn deepl(level: ContextLevel) -> Plan {
    let takes = Takes {
        context: true,
        glossary: true,
        formality: true,
    };
    Plan::preset(ContextPreset::Standard, Audience::Mt(takes), level)
}

/// A config with an engine of each kind.
fn config(context: &str) -> Config {
    let text = format!(
        r#"[project]
source = "en"
locales = ["nl", "de", "uk"]
[[engine]]
id = "claude"
kind = "llm"
provider = "anthropic"
model = "m"
secret = "ANTHROPIC_API_KEY"
[[engine]]
id = "deepl"
kind = "deepl"
secret = "DEEPL_KEY"
[[engine]]
id = "local"
kind = "libretranslate"
url = "http://localhost:5000"
{context}"#
    );
    reef_config::read("reef.toml", &text).unwrap_or_else(|errors| panic!("{errors}"))
}

/// Screenshots of one message.
struct Shots;

impl Screens for Shots {
    fn screenshot(&self, key: &Key, locale: &Locale) -> Option<Screenshot> {
        (key.as_str() == "invoices.count" && locale.to_string() == "nl").then(|| Screenshot {
            digest: "sha256:5e1f".to_owned(),
            media_type: "image/png".to_owned(),
            bytes: Some(vec![137, 80].into()),
        })
    }
}
