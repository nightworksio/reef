//! What a translator or an engine is given with a string, by level.
//!
//! [`assemble`] takes the message to translate ([`Subject`]), what the project
//! knows besides ([`Material`]: glossary, style guide, memory, code and
//! screenshots) and a [`Plan`] for one engine and one locale, and answers a
//! [`Payload`]: engine-neutral, structured, redacted, and within the request's
//! budget. [`render`] writes it out as plain text or JSON for a language
//! model, and as texts and parameters for a translation API.
//!
//! # Levels
//!
//! | Level | Adds |
//! |---|---|
//! | 0 | The message alone: its texts, each placeholder and tag to keep, and the plural categories the target language needs |
//! | 1 | Key, catalog file, description, length limit, what its plurals and selects choose by, glossary terms, style guide, memory suggestions |
//! | 2 | Each place the code uses it, with the lines around it, the component and the variables passed; the messages beside it, first those the same files use |
//! | 3 | A screenshot, through [`Screens`] |
//!
//! A translation API gets only what it has a parameter for ([`Takes`]): the
//! key, the description and the messages beside it as context, the glossary,
//! and the formality.
//!
//! # Budget
//!
//! A request may carry so many tokens or characters ([`Plan::request`]).
//! Tokens are estimated: one for each four bytes of ASCII and one for every
//! other character. While a payload is over, one piece is dropped at a time,
//! lowest value first, in the order of [`Part`]: neighbours (farthest first),
//! code snippets, the style guide's free text, memory suggestions (lowest
//! score first), style rules, usages, the tone, the file. The message, its
//! placeholders and forms, the key, the description, the length, the glossary
//! and the formality stay; a payload that is over with those alone says so in
//! [`Fit::over`].
//!
//! # Redaction
//!
//! Every text in a payload is a [`Clean`], which only the redactor makes,
//! while the payload is assembled. The payload's types cannot be built
//! outside this crate. So what reaches an engine has passed
//! `lunarlight-redact`, by construction.
//!
//! # Determinism
//!
//! Nothing is kept in a hash map, the usages are sorted by file and line, and
//! the rest keeps the order of its source. The same arguments give the same
//! payload, the same renderings, and the same [`Payload::hash`] to key the
//! engine's cache on.

#![forbid(unsafe_code)]

mod assemble;
mod clean;
mod fit;
mod input;
mod keep;
mod payload;
mod plan;
mod pseudo;
pub mod render;

pub use assemble::assemble;
pub use clean::{Clean, Redactions, Rendered};
pub use fit::tokens;
pub use input::{Code, Material, Scanned, Screens, Screenshot, Subject};
pub use keep::kept;
pub use payload::{
    Fit, Form, FormKind, Neighbour, Part, Payload, Picture, Place, Placeholder, PlaceholderKind,
    Remembered, Rule, Shot, Snippet, Source, Style, Term, Text,
};
pub use plan::{Audience, Plan, Takes};
pub use pseudo::{marked, pseudo};
pub use reef_config::{ContextPreset, PerRequest};
