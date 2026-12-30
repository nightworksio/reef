//! The engines as a run meets them: payloads `reef-context` assembled from a
//! small app, with credentials planted in its context, sent through the
//! egress policy to cassettes written from each API's documented shapes.
//! No live API is asked, and no real key is used.

#![cfg(test)]

mod build;
mod cache;
mod chain;
mod gather;
mod llm;
mod mt;
mod project;
mod pseudo;
mod validate;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use lunarlight_cassette::{Cassette, Limits, Matching, Replay};
use lunarlight_egress::{Egress, Policy};
use lunarlight_http::{Http, HttpError, Request, Response};
use lunarlight_redact::Redactor;
use lunarlight_secret::Secret;
use lunarlight_testkit::{FakeResolver, FakeSecrets};
use reef_checks::Guides;
use reef_config::Config;
use reef_context::{Material, Payload, Plan, Subject};
use reef_engines::{Any, Ask, Engine, EngineError, Kind, Proposal, Proposed};
use reef_memory::{Glossary, Memory};
use reef_model::{Catalog, Entry, FormatId, Key, Locale, Message, Syntax, Variant, When};

/// A credential this process holds, which the redactor is told of.
pub(crate) const KNOWN: &str = "horse-battery-staple-41";

/// A token with GitHub's shape, written with a seam so that a scanner of the
/// repository does not take the test for a leak.
pub(crate) fn github() -> String {
    "gh<>p_9fJ2kLm4Np6Qr8St0Uv2Wx4Yz6Ab8Cd0Ef2G".replace("<>", "")
}

/// What a future answers, for one that answers at once, as every fake and
/// cassette here does.
pub(crate) fn now<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(answer) => answer,
        Poll::Pending => panic!("a future of these tests answers at once"),
    }
}

pub(crate) fn locale(tag: &str) -> Locale {
    tag.parse().expect("a language tag")
}

pub(crate) fn entry(key: &str, message: Message, description: Option<&str>) -> Entry {
    Entry {
        key: Key::new(key),
        message,
        description: description.map(str::to_owned),
        state: None,
        references: Vec::new(),
    }
}

pub(crate) fn plurals(syntax: Syntax, one: &str, other: &str) -> Message {
    let variant = |category: &str, text: &str| Variant {
        when: vec![When::Plural(category.to_owned())],
        text: text.to_owned(),
    };
    Message {
        syntax,
        variants: vec![variant("one", one), variant("other", other)],
    }
}

/// `lang/en/invoices.php`, with a credential in a description.
pub(crate) fn english() -> Catalog {
    let plain = |text| Message::new(Syntax::Plain, text);
    Catalog {
        path: "lang/en/invoices.php".to_owned(),
        locale: locale("en"),
        namespace: Some("invoices".to_owned()),
        entries: vec![
            entry("invoices.title", plain("Invoices"), None),
            entry(
                "invoices.count",
                plurals(
                    Syntax::Plain,
                    "You have :count invoice",
                    "You have :count invoices",
                ),
                Some("Above the list of a customer's invoices."),
            ),
            entry(
                "invoices.pay",
                plain("Pay <b>now</b>"),
                Some(&format!("Staging login: password={KNOWN}")),
            ),
            entry("invoices.paid", plain("Paid on :date"), None),
            entry(
                "invoices.debug",
                plain(&format!("Debug token {}", github())),
                None,
            ),
        ],
    }
}

/// `resources/js/locales/en.json`, in ICU.
pub(crate) fn icu() -> Catalog {
    Catalog {
        path: "resources/js/locales/en.json".to_owned(),
        locale: locale("en"),
        namespace: None,
        entries: vec![entry(
            "files",
            Message::new(Syntax::Icu, "{count, plural, one {# file} other {# files}}"),
            None,
        )],
    }
}

pub(crate) const GLOSSARY: &str = r#"
[[term]]
source = "invoice"
locale.nl = { use = "factuur" }
locale.de = { use = "Rechnung" }
"#;

/// Everything the project knows.
pub(crate) struct Project {
    pub(crate) english: Catalog,
    pub(crate) icu: Catalog,
    pub(crate) glossary: Glossary,
}

impl Project {
    pub(crate) fn new() -> Self {
        Self {
            english: english(),
            icu: icu(),
            glossary: Glossary::read("glossary.toml", GLOSSARY).expect("the glossary"),
        }
    }

    pub(crate) fn catalog(&self, key: &str) -> &Catalog {
        if key == "files" {
            &self.icu
        } else {
            &self.english
        }
    }

    pub(crate) fn entry(&self, key: &str) -> &Entry {
        let entries = &self.catalog(key).entries;
        entries
            .iter()
            .find(|entry| entry.key.as_str() == key)
            .expect("the key")
    }

    pub(crate) fn subject<'a>(&'a self, key: &str, target: &'a Locale) -> Subject<'a> {
        Subject {
            catalog: self.catalog(key),
            format: FormatId::LaravelPhp,
            entry: self.entry(key),
            target,
            translations: None,
            max_length: None,
        }
    }

    pub(crate) fn material<'a>(&'a self, memory: Option<&'a Memory>) -> Material<'a> {
        Material {
            glossary: Some(&self.glossary),
            memory,
            ..Material::default()
        }
    }

    /// The payload `config` plans for `engine`, of `key` into `target`.
    pub(crate) fn payload(
        &self,
        config: &Config,
        engine: &str,
        key: &str,
        target: &str,
    ) -> Payload {
        self.payload_with(config, engine, key, target, &self.material(None))
    }

    pub(crate) fn payload_with(
        &self,
        config: &Config,
        engine: &str,
        key: &str,
        target: &str,
        material: &Material<'_>,
    ) -> Payload {
        let target = locale(target);
        let plan = Plan::for_engine(config, engine, &target).expect("the engine");
        reef_context::assemble(&self.subject(key, &target), material, &plan, &redactor())
    }
}

/// The redactor a run makes: everything that ships, and the credential this
/// process holds.
pub(crate) fn redactor() -> Redactor {
    Redactor::builder()
        .known(vec![Secret::named("STRIPE_KEY", KNOWN)])
        .build()
        .expect("the rules that ship")
}

/// An engine of each kind.
pub(crate) const ENGINES: &str = r#"
[[engine]]
id = "claude"
kind = "llm"
provider = "anthropic"
model = "claude-sonnet-5-5"
secret = "ANTHROPIC_API_KEY"
max_tokens = 1024
[[engine]]
id = "gpt"
kind = "llm"
provider = "openai"
model = "gpt-6.2-astra"
secret = "OPENAI_API_KEY"
max_tokens = 1024
[[engine]]
id = "mistral"
kind = "llm"
provider = "mistral"
model = "mistral-medium-latest"
secret = "MISTRAL_API_KEY"
max_tokens = 1024
[[engine]]
id = "ollama"
kind = "llm"
provider = "openai-compatible"
url = "http://localhost:11434/v1/"
model = "qwen3"
max_tokens = 1024
[[engine]]
id = "deepl"
kind = "deepl"
secret = "DEEPL_KEY"
[[engine]]
id = "google"
kind = "google"
secret = "GOOGLE_TOKEN"
project = "reef-test"
location = "us-central1"
glossary = "terms"
[[engine]]
id = "azure"
kind = "azure"
secret = "AZURE_KEY"
region = "westeurope"
[[engine]]
id = "libre"
kind = "libretranslate"
url = "http://localhost:5000"
secret = "LIBRE_KEY"
"#;

/// A config with every engine, level 1, and `more`.
pub(crate) fn config(more: &str) -> Config {
    let text = format!(
        "[project]\nsource = \"en\"\nlocales = [\"nl\", \"pl\", \"de\"]\n[context]\nlevel = 1\n{ENGINES}{more}"
    );
    reef_config::read("reef.toml", &text).unwrap_or_else(|errors| panic!("{errors}"))
}

/// The keys of every engine, none of them real.
pub(crate) fn secrets() -> FakeSecrets {
    FakeSecrets::default()
        .with("ANTHROPIC_API_KEY", "test-anthropic")
        .with("OPENAI_API_KEY", "test-openai")
        .with("MISTRAL_API_KEY", "test-mistral")
        .with("DEEPL_KEY", "test-deepl")
        .with("GOOGLE_TOKEN", "test-google")
        .with("AZURE_KEY", "test-azure")
        .with("LIBRE_KEY", "test-libre")
}

/// A cassette, replayed, with every request it is sent kept for the test.
pub(crate) struct Wire {
    replay: Replay,
    sent: Mutex<Vec<Request>>,
}

impl Wire {
    pub(crate) fn new(cassette: &str) -> Self {
        let cassette = Cassette::from_json(cassette, Limits::new()).expect("the cassette reads");
        let matching = Matching::default()
            .header("Authorization")
            .header("x-api-key")
            .header("anthropic-version")
            .header("Ocp-Apim-Subscription-Key")
            .header("Ocp-Apim-Subscription-Region");
        Self {
            replay: Replay::new(cassette).matching(matching),
            sent: Mutex::new(Vec::new()),
        }
    }

    /// The wire, which refuses a request nothing answers as it always does,
    /// and lets it pass at [`finish`](Self::finish): for a test of what was
    /// sent, and not of what came back.
    pub(crate) fn strays_answered(self) -> Self {
        Self {
            replay: self.replay.strays_answered(),
            ..self
        }
    }

    /// Every body sent, as text.
    pub(crate) fn bodies(&self) -> Vec<String> {
        let sent = self.sent.lock().expect("the requests");
        sent.iter()
            .map(|request| String::from_utf8(request.body.clone()).expect("text"))
            .collect()
    }

    /// Whether every exchange was asked for, and nothing else, and no planted
    /// credential was in what was sent.
    #[track_caller]
    pub(crate) fn finish(&self) {
        self.replay
            .finish()
            .unwrap_or_else(|strayed| panic!("{strayed}"));
        for body in self.bodies() {
            for planted in [KNOWN.to_owned(), github()] {
                assert!(!body.contains(&planted), "a credential was sent: {body}");
            }
        }
    }
}

impl Http for Wire {
    fn send(&self, request: Request) -> impl Future<Output = Result<Response, HttpError>> + Send {
        self.sent
            .lock()
            .expect("the requests")
            .push(request.clone());
        self.replay.send(request)
    }
}

/// A resolver where every API's host is out on the internet.
pub(crate) fn resolver() -> FakeResolver {
    let out: std::net::IpAddr = "192.88.99.10".parse().expect("an address");
    [
        "api.anthropic.com",
        "api.openai.com",
        "api.mistral.ai",
        "api.deepl.com",
        "api-free.deepl.com",
        "translation.googleapis.com",
        "api.cognitive.microsofttranslator.com",
    ]
    .into_iter()
    .fold(FakeResolver::default(), |resolver, host| {
        resolver.with(host, [out])
    })
}

/// Every engine of `config`, sending to `wire`.
pub(crate) fn engines<'w>(config: &Config, wire: &'w Wire) -> Engines<'w> {
    let (built, unbuilt) = now(reef_engines::build(config, &secrets(), network(wire)));
    assert_eq!(unbuilt, []);
    built
}

pub(crate) type Engines<'w> = BTreeMap<String, Any<Egress<&'w Wire, FakeResolver>>>;

/// What `engine` answers for `payload` alone.
pub(crate) fn ask(engine: &impl Engine, payload: &Payload) -> Result<Proposal, EngineError> {
    ask_counting(engine, payload).0
}

/// What `engine` answers for `payload` alone, and what asking cost.
pub(crate) fn ask_counting(
    engine: &impl Engine,
    payload: &Payload,
) -> (Result<Proposal, EngineError>, u64) {
    let mut proposed = now(engine.propose(&[Ask {
        payload,
        draft: None,
    }]));
    assert_eq!(proposed.answers.len(), 1);
    (proposed.answers.remove(0), proposed.spent)
}

/// The client every engine sends through in these tests: the cassette,
/// behind the egress policy.
pub(crate) fn network<'w>(
    wire: &'w Wire,
) -> impl Fn(Policy) -> Result<Egress<&'w Wire, FakeResolver>, String> + 'w {
    network_with(wire, Some(resolver))
}

/// The client of [`network`], with hosts found by what `resolver` makes, or
/// none at all where there is no resolver. Every test makes its clients
/// here, so `build` is compiled once for them all, and measured as one.
pub(crate) fn network_with<'w>(
    wire: &'w Wire,
    resolver: Option<fn() -> FakeResolver>,
) -> impl Fn(Policy) -> Result<Egress<&'w Wire, FakeResolver>, String> + 'w {
    move |policy| {
        let resolver = resolver.ok_or_else(|| "no roots".to_owned())?;
        Ok(Egress::new(wire, resolver(), policy))
    }
}
