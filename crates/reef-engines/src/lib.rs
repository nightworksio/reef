//! The engines that propose translations, behind one port.
//!
//! - [`Engine`], the port: it is handed an [`Ask`], which holds nothing but a
//!   [`Payload`](reef_context::Payload) that `reef-context` assembled and
//!   redacted, and an earlier [`Attempt`], redacted as well. It answers a
//!   [`Proposal`]: plain texts, a confidence and its id.
//! - [`validate`] and [`accept`], which hold a proposal to the message: a
//!   text for each condition the target language needs, its plural
//!   categories, the placeholders and tags of the source, and syntax that
//!   reads. Only [`accept`] makes a [`Translation`]; what fails is a list of
//!   [`Problem`]s, which are check results (AGENTS.md, rule 3).
//! - [`Llm`]: Anthropic, `OpenAI`, Mistral and any `OpenAI`-compatible API
//!   such as Ollama, with structured output, through `lunarlight-llm`.
//! - [`Mt`]: `DeepL` (glossaries, formality, context), Google Cloud
//!   Translation v3 (glossaries), Azure AI Translator and `LibreTranslate`,
//!   with placeholders kept from them as each API allows.
//! - [`Human`], which asks people through the editor's queue.
//! - [`prepare`] and [`Run`]: the chain of a route, with the memory's exact
//!   match first, a retry with the problems, review by the next engine,
//!   fallback on errors, the [`Cache`] and the run's budget.
//! - [`build`]: the engines of `reef.toml`, with keys from
//!   `lunarlight-secret` and every request through `lunarlight-egress`.
//! - [`project`]: a whole project translated, as `reef translate` does it:
//!   its catalogs read, the messages to translate prepared, and what came of
//!   them written back into each catalog, sidecar and memory, touching
//!   nothing else.
//!
//! An engine is generic over the client it sends through, and is only made
//! with an [`Egress`](lunarlight_egress::Egress), so every request has
//! passed the egress policy. Nothing here names a runtime, so the crate
//! builds for wasm32 and a Worker translates with it.

#![forbid(unsafe_code)]

mod build;
mod cache;
mod chain;
mod doctor;
mod error;
mod given;
mod human;
mod llm;
mod mt;
mod port;
pub mod project;
mod proposal;
mod protect;
mod spent;
mod validate;
mod wire;

pub use build::{Any, Unbuilt, build, policy};
pub use cache::{Cache, CacheError, InMemory, Jsonl, key};
pub use chain::{Done, Job, MEMORY, Outcome, Run, prepare};
pub use doctor::keys;
pub use error::EngineError;
pub use given::{given, redactor};
pub use human::{Human, Wanted};
pub use llm::{INSTRUCTIONS, Llm, schema};
pub use mt::Mt;
pub use port::{Ask, DynEngine, Engine, Kind, Proposed};
pub use proposal::{Attempt, Proposal, Said};
pub use spent::{DynTally, Reserved, Spent, Tally, Uncounted, affordable};
pub use validate::{Problem, Translation, accept, validate};
