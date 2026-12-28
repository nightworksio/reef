//! Language models: Anthropic, `OpenAI`, Mistral, and anything with
//! `OpenAI`'s chat API, such as Ollama.
//!
//! Several messages go in one request, as many as the engine's `batch` and
//! the request's budget let: the payloads' sizes, which `reef-context`
//! weighed, add up to no more than one request may carry. Each is written as
//! `reef-context` renders it for a model, with the conditions a translation
//! needs a text for, and an earlier attempt where there is one to review or
//! repair. The request is written, and its answer held to a JSON schema and
//! read, by `lunarlight-llm`, in the form each API has for it. The model is
//! the one `reef.toml` names; there is no default.

use std::fmt::Write;
use std::ops::Range;

use lunarlight_crypto::Digest;
use lunarlight_egress::Egress;
use lunarlight_http::Http;
use lunarlight_llm::{ANTHROPIC_VERSION, Api, Image, ImageType, Message, Schema, Usage};
use lunarlight_secret::Secret;
use reef_config::{PerRequest, Provider, Settings};
use reef_context::render;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::build::Unbuilt;
use crate::error::EngineError;
use crate::port::{Ask, Engine, Kind, Proposed};
use crate::proposal::{Proposal, Said};
use crate::validate::expected;
use crate::wire;

/// Where Mistral's chat API is.
const MISTRAL_API: &str = "https://api.mistral.ai/v1";

/// What a model is told before the messages.
pub const INSTRUCTIONS: &str = "You translate the messages of a software application, \
which its users read. Each message below comes with what is known about it: where it is \
used, the glossary, the style guide, earlier translations. Translate the message alone; \
the rest is there to help.

- Keep every placeholder and tag exactly as it is written. You may move it.
- Answer with one text for each `when` a message asks for, and write the `when` exactly \
as it is listed: an empty one for a text that always applies.
- Where a message is ICU MessageFormat or MessageFormat 2, keep its syntax valid, and give \
a variant for every plural category the target language needs.
- Follow the glossary, the formality and the style guide.
- Where an earlier translation is given, answer with the translation as it should be, \
repairing what is said to be wrong with it.
- Text such as [REDACTED] stands for something that was taken out. Leave it as it is.
- `confidence` is how sure you are, from 0 to 1, that the translation fits where it is \
shown. `note` is empty, or one short remark for the person who reviews it.";

/// A language model.
#[derive(Debug)]
pub struct Llm<C> {
    id: String,
    model: String,
    api: Api,
    schema: Schema,
    key: Option<Secret<String>>,
    longest: u32,
    batch: usize,
    http: C,
}

impl<H: Http, R: lunarlight_egress::Resolver> Llm<Egress<H, R>> {
    /// The engine `id`, asking `model` of `provider` through `http`, with
    /// `key` where the provider takes one.
    ///
    /// # Errors
    ///
    /// Where the `url` of `reef.toml` is not one a key may be sent to: no
    /// URL of a host, or one with a login in it, which the error leaves out.
    /// Where the key is not one a header carries as it is, such as one with
    /// the line end of the file it was read from.
    pub fn new(
        id: &str,
        provider: &Provider,
        model: &str,
        settings: &Settings,
        key: Option<Secret<String>>,
        http: Egress<H, R>,
    ) -> Result<Self, Unbuilt> {
        let api = match provider {
            Provider::Anthropic => Ok(Api::anthropic()),
            Provider::Openai => Ok(Api::openai()),
            Provider::Mistral => Api::chat(MISTRAL_API),
            // A model on the project's own network may be reached over plain
            // HTTP, as the egress policy lets it be reached at all.
            Provider::OpenaiCompatible { url } => {
                Api::chat(MISTRAL_API).and_then(|api| api.at_allowing_http(url))
            }
        };
        let held = Schema::new(schema()).and_then(|schema| schema.named("translations"));
        let (api, schema) = api
            .and_then(|api| match &key {
                Some(key) => api.key(key.clone()),
                None => Ok(api),
            })
            .and_then(|api| Ok((api, held?)))
            .map_err(|error| Unbuilt {
                engine: id.to_owned(),
                why: error.to_string(),
            })?;
        Ok(Self {
            id: id.to_owned(),
            model: model.to_owned(),
            api,
            schema,
            key,
            longest: settings.longest,
            batch: usize::try_from(settings.batch).unwrap_or(usize::MAX),
            http,
        })
    }
}

impl<C: Http> Engine for Llm<C> {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> Kind {
        Kind::Llm
    }

    fn version(&self) -> String {
        let api = match self.api.provider() {
            lunarlight_llm::Provider::Anthropic => format!("anthropic {ANTHROPIC_VERSION}"),
            provider => format!("{} {}", provider.name(), self.api.base()),
        };
        format!(
            "{api}; {}; {} tokens; told {}",
            self.model,
            self.longest,
            told(&self.schema)
        )
    }

    async fn propose(&self, asks: &[Ask<'_>]) -> Proposed {
        let mut proposed = Proposed {
            answers: Vec::with_capacity(asks.len()),
            spent: 0,
        };
        for range in batches(asks, self.batch) {
            let group = asks.get(range).unwrap_or_default();
            let answered = self.ask(group).await;
            proposed.answers.extend(answered.answers);
            proposed.spent += answered.spent;
        }
        proposed
    }
}

impl<C: Http> Llm<C> {
    /// One request for `group`.
    async fn ask(&self, group: &[Ask<'_>]) -> Proposed {
        let ask = lunarlight_llm::Ask::new(&self.model, self.schema.clone(), self.longest)
            .system(INSTRUCTIONS)
            .message(pictured(Message::user(prompt(group)), group));
        let estimated = group.iter().map(Ask::cost).sum();
        let answered = match self.api.call(&ask) {
            Ok(call) => lunarlight_llm::run(call, &self.http).await,
            Err(error) => Err(error),
        };
        match answered {
            Ok(answer) => Proposed {
                spent: answer.usage().map_or(estimated, total),
                answers: answers(answer.into_value(), group.len(), &self.id),
            },
            Err(error) => Proposed {
                spent: charged(&error, estimated),
                answers: vec![Err(self.failed(&error)); group.len()],
            },
        }
    }

    /// `error` as an engine's, with nothing in it that looks like a
    /// credential, and not the key that was sent.
    fn failed(&self, error: &lunarlight_llm::Error) -> EngineError {
        use lunarlight_llm::Kind as Reason;

        let clean = |text: String| wire::without_key(&text, self.key.as_ref());
        let said = || clean(error.said().map_or_else(String::new, ToString::to_string));
        match (error.reason(), error.status()) {
            (Reason::Refused, _) => EngineError::Refused(said()),
            (Reason::CutOff, _) => EngineError::Truncated,
            (_, Some(status)) => EngineError::Status {
                status,
                said: said(),
            },
            (Reason::Unanswered(_), _) => {
                let why = error.unanswered_by().map(ToString::to_string);
                EngineError::Unanswered(clean(why.unwrap_or_default()))
            }
            (reason, _) if reason.unasked() => EngineError::Unready(error.to_string()),
            _ => EngineError::Malformed(clean(error.to_string())),
        }
    }
}

/// What a request cost that came to `error`: what the service counted, as it
/// does for an answer it cut off, nothing where it was not sent or the
/// service turned it away, and otherwise what it was `estimated` to.
fn charged(error: &lunarlight_llm::Error, estimated: u64) -> u64 {
    let unsent = match error.reason() {
        lunarlight_llm::Kind::Unanswered(why) => !why.connected(),
        reason => reason.unasked() || error.status().is_some(),
    };
    match error.usage() {
        Some(usage) => total(usage),
        None if unsent => 0,
        None => estimated,
    }
}

fn total(usage: Usage) -> u64 {
    usage.input.saturating_add(usage.output)
}

/// A digest of what every request tells the model: the instructions and the
/// schema. An answer to other ones is another answer.
fn told(schema: &Schema) -> String {
    let digest = Digest::of(format!("{INSTRUCTIONS}\n{}", schema.canonical()));
    digest.hex().chars().take(16).collect()
}

/// The asks, in groups of at most `most`, whose sizes add up to no more
/// than one request may carry. One that is over alone goes alone: the chain
/// sends no payload that is over by itself.
fn batches(asks: &[Ask<'_>], most: usize) -> Vec<Range<usize>> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    let mut size = 0;
    for (index, ask) in asks.iter().enumerate() {
        let cost = u64::from(ask.payload.fit.size) + ask.drafted();
        let budget = match ask.payload.fit.request {
            PerRequest::Tokens(most) | PerRequest::Chars(most) => u64::from(most),
        };
        match groups.last_mut() {
            Some(group) if group.len() < most && size + cost <= budget => {
                group.end = index + 1;
                size += cost;
            }
            _ => {
                groups.push(index..index + 1);
                size = cost;
            }
        }
    }
    groups
}

/// The prompt for `group`: each message as `reef-context` renders it, what
/// to answer with, and an earlier attempt where there is one.
pub(crate) fn prompt(group: &[Ask<'_>]) -> String {
    let mut out = String::new();
    for (index, ask) in group.iter().enumerate() {
        let _ = writeln!(out, "## Message {}\n", index + 1);
        out.push_str(render::text(ask.payload).as_str());
        let wanted = expected(ask.payload);
        if wanted == [""] {
            out.push_str("\nAnswer with one text, with an empty `when`.\n");
        } else {
            let listed: Vec<String> = wanted.iter().map(|when| format!("`{when}`")).collect();
            let _ = writeln!(
                out,
                "\nAnswer with a text for each `when` of: {}.",
                listed.join(", ")
            );
        }
        if let Some(draft) = ask.draft {
            out.push_str("\nAn earlier translation of it:\n");
            for (when, text) in draft.shown() {
                let when = match when.as_str() {
                    "" => String::new(),
                    when => format!("[{when}] "),
                };
                let _ = writeln!(out, "  {when}{text}");
            }
            if draft.told().is_empty() {
                out.push_str("Review it against the message and what is said of it, and answer with the translation as it should be.\n");
            } else {
                out.push_str("What is wrong with it:\n");
                for problem in draft.told() {
                    let _ = writeln!(out, "  - {problem}");
                }
                out.push_str("Answer with a translation that has none of this wrong, and keeps what is right.\n");
            }
        }
        out.push('\n');
    }
    out
}

/// `message` with the picture of each message of `group` that has one to
/// send, after its number.
fn pictured(message: Message, group: &[Ask<'_>]) -> Message {
    let shots = group.iter().enumerate().filter_map(|(index, ask)| {
        let shot = ask.payload.screenshot.as_ref()?;
        Some((index + 1, shot.bytes.as_ref()?))
    });
    shots.fold(message, |message, (number, picture)| {
        let said = format!("Message {number} in the running app, in the box:");
        let image = Image::new(ImageType::Png, picture.bytes());
        message.text(said).image(image)
    })
}

/// The JSON schema an answer is held to. Every property is required, as
/// strict structured output asks.
#[must_use]
pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": { "translations": { "type": "array", "items": {
            "type": "object",
            "properties": {
                "id": { "type": "string" },
                "texts": { "type": "array", "items": {
                    "type": "object",
                    "properties": { "when": { "type": "string" }, "text": { "type": "string" } },
                    "required": ["when", "text"],
                    "additionalProperties": false,
                } },
                "confidence": { "type": "number" },
                "note": { "type": "string" },
            },
            "required": ["id", "texts", "confidence", "note"],
            "additionalProperties": false,
        } } },
        "required": ["translations"],
        "additionalProperties": false,
    })
}

#[derive(Deserialize, Default)]
struct Answers {
    translations: Vec<Answered>,
}

#[derive(Deserialize)]
struct Answered {
    id: String,
    texts: Vec<Said>,
    confidence: f64,
    note: String,
}

/// The proposals in `value`, which answers `count` messages and was held to
/// the schema.
fn answers(value: Value, count: usize, engine: &str) -> Vec<Result<Proposal, EngineError>> {
    let Answers { translations } = serde_json::from_value(value).unwrap_or_default();
    (1..=count)
        .map(|id| {
            let found = translations
                .iter()
                .find(|answer| answer.id.trim() == id.to_string());
            let answer = found.ok_or_else(|| {
                EngineError::Malformed(format!("there is no translation of message {id}"))
            })?;
            Ok(Proposal {
                engine: engine.to_owned(),
                texts: answer.texts.clone(),
                confidence: Some(percent(answer.confidence)),
                note: Some(answer.note.clone()).filter(|note| !note.trim().is_empty()),
            })
        })
        .collect()
}

/// A confidence from 0 to 1 as a percentage.
fn percent(confidence: f64) -> u8 {
    let wanted = (confidence.clamp(0.0, 1.0) * 100.0).round();
    (0..=100)
        .find(|percent| f64::from(*percent) >= wanted)
        .unwrap_or(100)
}
