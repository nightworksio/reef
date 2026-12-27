//! The rules of the gate, configured per locale.
//!
//! One implementation of each rule, for `reef check` and for the engines,
//! which hold every proposal to it before it may become a translation.
//!
//! - [`validate`]: a translation held to its [`Original`], text by text: a
//!   text for each condition the language needs (`missing`, `plurals`), the
//!   placeholders (`placeholders`) and tags (`markup`) of the source, syntax
//!   that reads (`syntax`), with the plural categories, arguments and markup
//!   of ICU `MessageFormat` and `MessageFormat` 2 read by
//!   `lunarlight-messageformat`, and the length its place takes (`length`).
//! - [`guided`]: what the glossary (`glossary`) and the language's style
//!   guide (`formality`, and `length` as a ratio to the source) ask of it.
//! - [`message`]: both, for one translation a person wrote, as serious as
//!   `reef.toml` makes each: what the editor shows of a message, and holds
//!   a translation to before it is written.
//! - [`check`]: a whole [`Project`] held to the gate: keys that are missing,
//!   unused by the code, orphans or outdated, the texts the code shows as it
//!   writes them (`hardcoded`), each translation by the two
//!   above, and each source text by its syntax. It answers a
//!   `lunarlight-doctor` report, which renders as text, JSON, GitHub
//!   annotations, Markdown and SARIF.
//!
//! Each problem is as serious as `[checks]` in `reef.toml` makes its check
//! for the language: `off`, `warn` or `error`.
//!
//! What is left: Markdown links are not compared yet (markup is compared by its
//! tags), and a length is counted in characters as Rust counts them, not in what
//! a reader sees as one. Lunarlight has what both need.
//!
//! Nothing here reads a file, the time or the network, so the crate builds
//! for wasm32 and a Worker runs it.

#![forbid(unsafe_code)]

mod names;
mod original;
mod problem;
mod project;
mod report;
mod rules;
mod text;
mod when;

pub use original::{Original, Said};
pub use problem::Problem;
pub use project::{
    Hardcoded, Note, Project, Source, Target, Unknown, Usages, Used, check, message, said,
};
pub use report::{Explained, NAME, explained};
pub use rules::{Guides, guided};
pub use text::{too_long, validate, validate_written};
pub use when::{conditions, written};
