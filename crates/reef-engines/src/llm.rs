//! Language models: Anthropic, `OpenAI`, Mistral, and anything with
//! `OpenAI`'s chat API, such as Ollama.
//!
//! Several messages go in one request, as many as the engine's `batch` and
//! the request's budget let: the payloads' sizes, which `reef-context`
//! weighed, add up to no more than one request may carry. Each is written as
//! `reef-context` renders it for a model, with the conditions a translation
//! needs a text for, and an earlier attempt where there is one to review or
//! repair. The answer is held to a JSON schema in the way each API offers:
//! Anthropic's `output_config.format`, `OpenAI`'s `text.format` in the
//! Responses API, and `response_format` in the chat API of Mistral and the
//! rest. The model is the one `reef.toml` names; there is no default.

use std::fmt::Write;
use std::ops::Range;

use lunarlight_egress::Egress;
use lunarlight_http::{Http, Method, Request};
use lunarlight_secret::{Secret, SecretText};
use reef_config::{PerRequest, Provider, Settings};
use reef_context::{render, tokens};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::EngineError;
use crate::port::{Ask, Engine, Kind};
use crate::proposal::{Proposal, Said};
use crate::validate::expected;
use crate::wire;

/// The version of Anthropic's API the requests are written for.
pub const ANTHROPIC_VERSION: &str = "2026-10-21";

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
    key: Option<Secret<String>>,
    longest: u32,
    batch: usize,
    http: C,
}

/// The API a model is asked through.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Api {
    /// Anthropic's Messages API.
    Anthropic,
    /// `OpenAI`'s Responses API.
    Responses,
    /// `OpenAI`'s chat API, as Mistral, Ollama and others offer it, at this
    /// base URL.
    Chat(String),
}

impl<H: Http, R: lunarlight_egress::Resolver> Llm<Egress<H, R>> {
    /// The engine `id`, asking `model` of `provider` through `http`, with
    /// `key` where the provider takes one.
    #[must_use]
    pub fn new(
        id: &str,
        provider: &Provider,
        model: &str,
        settings: &Settings,
        key: Option<Secret<String>>,
        http: Egress<H, R>,
    ) -> Self {
        let api = match provider {
            Provider::Anthropic => Api::Anthropic,
            Provider::Openai => Api::Responses,
            Provider::Mistral => Api::Chat("https://api.mistral.ai/v1".to_owned()),
            Provider::OpenaiCompatible { url } => Api::Chat(url.trim_end_matches('/').to_owned()),
        };
        Self {
            id: id.to_owned(),
            model: model.to_owned(),
            api,
            key,
            longest: settings.longest,
            batch: usize::try_from(settings.batch).unwrap_or(usize::MAX),
            http,
        }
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
        let api = match &self.api {
            Api::Anthropic => format!("anthropic {ANTHROPIC_VERSION}"),
            Api::Responses => "openai responses".to_owned(),
            Api::Chat(url) => format!("chat {url}"),
        };
        format!("{api}; {}; {} tokens", self.model, self.longest)
    }

    async fn propose(&self, asks: &[Ask<'_>]) -> Vec<Result<Proposal, EngineError>> {
        let mut answered = Vec::with_capacity(asks.len());
        for range in batches(asks, self.batch) {
            let group = asks.get(range).unwrap_or_default();
            answered.extend(self.ask(group).await);
        }
        answered
    }
}

impl<C: Http> Llm<C> {
    /// One request for `group`.
    async fn ask(&self, group: &[Ask<'_>]) -> Vec<Result<Proposal, EngineError>> {
        let request = self.request(&prompt(group));
        let reply = wire::send(&self.http, request).await;
        match reply.and_then(|reply| self.read(&reply)) {
            Ok((text, spent)) => answers(&text, group.len(), &self.id, spent),
            Err(error) => vec![Err(error); group.len()],
        }
    }

    fn request(&self, prompt: &str) -> Request {
        let model = &self.model;
        let (url, body) = match &self.api {
            Api::Anthropic => (
                "https://api.anthropic.com/v1/messages".to_owned(),
                json!({
                    "model": model,
                    "max_tokens": self.longest,
                    "system": INSTRUCTIONS,
                    "messages": [{ "role": "user", "content": prompt }],
                    "output_config": { "format": { "type": "json_schema", "schema": schema() } },
                }),
            ),
            Api::Responses => (
                "https://api.openai.com/v1/responses".to_owned(),
                json!({
                    "model": model,
                    "instructions": INSTRUCTIONS,
                    "input": prompt,
                    "max_output_tokens": self.longest,
                    "store": false,
                    "text": { "format": {
                        "type": "json_schema", "name": "translations", "strict": true, "schema": schema(),
                    } },
                }),
            ),
            Api::Chat(base) => (
                format!("{base}/chat/completions"),
                json!({
                    "model": model,
                    "messages": [
                        { "role": "system", "content": INSTRUCTIONS },
                        { "role": "user", "content": prompt },
                    ],
                    "max_tokens": self.longest,
                    "response_format": { "type": "json_schema", "json_schema": {
                        "name": "translations", "strict": true, "schema": schema(),
                    } },
                }),
            ),
        };
        let request = wire::json(Method::Post, &url, &body);
        match (&self.api, &self.key) {
            (_, None) => request,
            (Api::Anthropic, Some(key)) => request
                .header("anthropic-version", SecretText::plain(ANTHROPIC_VERSION))
                .header("x-api-key", SecretText::secret(key.clone())),
            (_, Some(key)) => request.bearer(key.clone()),
        }
    }

    /// The text of the answer, and the tokens it cost.
    fn read(&self, reply: &Value) -> Result<(String, u64), EngineError> {
        let malformed = || EngineError::Malformed("the answer holds no text".to_owned());
        let spent = |input, output| wire::count(reply, input) + wire::count(reply, output);
        match &self.api {
            Api::Anthropic => {
                let content = wire::at(reply, &["content"]).and_then(Value::as_array);
                let text = content
                    .into_iter()
                    .flatten()
                    .find(|block| wire::text(block, &["type"]) == Some("text"))
                    .and_then(|block| wire::text(block, &["text"]));
                match wire::text(reply, &["stop_reason"]) {
                    Some("refusal") => {
                        Err(EngineError::Refused(text.unwrap_or_default().to_owned()))
                    }
                    Some("max_tokens") => Err(EngineError::Truncated),
                    _ => Ok((
                        text.ok_or_else(malformed)?.to_owned(),
                        spent(&["usage", "input_tokens"], &["usage", "output_tokens"]),
                    )),
                }
            }
            Api::Responses => {
                if wire::text(reply, &["status"]) == Some("incomplete") {
                    return Err(EngineError::Truncated);
                }
                let output = wire::at(reply, &["output"]).and_then(Value::as_array);
                let messages = output.into_iter().flatten();
                let parts = messages
                    .filter_map(|item| wire::at(item, &["content"]).and_then(Value::as_array))
                    .flatten();
                for part in parts {
                    if let Some(refusal) = wire::text(part, &["refusal"]) {
                        return Err(EngineError::Refused(refusal.to_owned()));
                    }
                    if let Some(text) = wire::text(part, &["text"]) {
                        let used = spent(&["usage", "input_tokens"], &["usage", "output_tokens"]);
                        return Ok((text.to_owned(), used));
                    }
                }
                Err(malformed())
            }
            Api::Chat(_) => {
                let choice = wire::at(reply, &["choices", "0"]).ok_or_else(malformed)?;
                if let Some(refusal) = wire::text(choice, &["message", "refusal"]) {
                    return Err(EngineError::Refused(refusal.to_owned()));
                }
                if wire::text(choice, &["finish_reason"]) == Some("length") {
                    return Err(EngineError::Truncated);
                }
                let text = wire::text(choice, &["message", "content"]).ok_or_else(malformed)?;
                let used = spent(&["usage", "prompt_tokens"], &["usage", "completion_tokens"]);
                Ok((text.to_owned(), used))
            }
        }
    }
}

/// The asks, in groups of at most `most`, whose sizes add up to no more
/// than one request may carry. One that is over alone goes alone: the chain
/// sends no payload that is over by itself.
fn batches(asks: &[Ask<'_>], most: usize) -> Vec<Range<usize>> {
    let mut groups = Vec::new();
    let (mut start, mut size) = (0, 0);
    for (index, ask) in asks.iter().enumerate() {
        let cost = weight(ask);
        let budget = match ask.payload.fit.request {
            PerRequest::Tokens(most) | PerRequest::Chars(most) => u64::from(most),
        };
        if index > start && (index - start >= most || size + cost > budget) {
            groups.push(start..index);
            (start, size) = (index, 0);
        }
        size += cost;
    }
    if start < asks.len() {
        groups.push(start..asks.len());
    }
    groups
}

/// What an ask costs: its payload, and the draft it carries.
fn weight(ask: &Ask<'_>) -> u64 {
    let draft = ask.draft.map_or(0, |draft| {
        let texts = draft.proposal().texts.iter();
        texts.map(|said| u64::from(tokens(&said.text))).sum()
    });
    u64::from(ask.payload.fit.size) + draft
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
            for said in &draft.proposal().texts {
                let when = if said.when.is_empty() {
                    String::new()
                } else {
                    format!("[{}] ", said.when)
                };
                let _ = writeln!(out, "  {when}{}", said.text);
            }
            if draft.problems().is_empty() {
                out.push_str("Review it against the message and what is said of it, and answer with the translation as it should be.\n");
            } else {
                out.push_str("What is wrong with it:\n");
                for problem in draft.problems() {
                    let _ = writeln!(out, "  - {problem}");
                }
                out.push_str("Answer with a translation that has none of this wrong, and keeps what is right.\n");
            }
        }
        out.push('\n');
    }
    out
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

#[derive(Deserialize)]
struct Answers {
    translations: Vec<Answered>,
}

#[derive(Deserialize)]
struct Answered {
    id: String,
    texts: Vec<Said>,
    #[serde(default)]
    confidence: Option<f64>,
    #[serde(default)]
    note: Option<String>,
}

/// The proposals in `text`, which answers `count` messages. What it cost is
/// counted on the first, so a run counts it once.
fn answers(
    text: &str,
    count: usize,
    engine: &str,
    spent: u64,
) -> Vec<Result<Proposal, EngineError>> {
    let parsed: Answers = match serde_json::from_str(text) {
        Ok(parsed) => parsed,
        Err(error) => return vec![Err(EngineError::Malformed(error.to_string())); count],
    };
    (1..=count)
        .map(|id| {
            let found = parsed
                .translations
                .iter()
                .find(|answer| answer.id.trim() == id.to_string());
            let answer = found.ok_or_else(|| {
                EngineError::Malformed(format!("there is no translation of message {id}"))
            })?;
            Ok(Proposal {
                engine: engine.to_owned(),
                texts: answer.texts.clone(),
                confidence: answer.confidence.map(percent),
                note: answer.note.clone().filter(|note| !note.trim().is_empty()),
                spent: if id == 1 { spent } else { 0 },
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
