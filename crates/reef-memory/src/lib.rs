//! Translation memory, glossary and style guides.
//!
//! - [`Memory`]: what was translated before, from one language into another,
//!   kept as an append-only JSONL file, with fuzzy [`lookup`](Memory::lookup)
//!   that abstracts placeholders, markup and numbers before it compares (see
//!   [`Abstracted`]) and explains every [`Score`].
//! - [`tmx`]: the memory in and out of TMX 1.4b, for other tools.
//! - [`Glossary`]: terms, their required and forbidden translations per
//!   locale, and the ones that are not translated.
//! - [`StyleGuide`]: per locale, how to address the reader, the tone, and
//!   rules, besides free text.
//!
//! The crate reads and writes no file and keeps no clock: the caller hands it
//! the text of a file and a [`Clock`](lunarlight_clock::Clock), and writes
//! what it answers. So it builds for wasm32, and a Worker runs it.

#![forbid(unsafe_code)]

mod error;
mod find;
mod glossary;
mod index;
mod line;
mod lookup;
mod memory;
mod score;
mod slots;
mod style;
pub mod tmx;
mod unit;
mod when;

#[cfg(test)]
mod testing;

pub use error::{Errors, Mistake};
pub use find::Case;
pub use glossary::{Forbidden, Glossary, Hit, Term, Translation};
pub use lookup::{Lookup, Note, Suggestion};
pub use memory::Memory;
pub use score::{Penalty, Score};
pub use slots::{Abstracted, Slot, SlotKind};
pub use style::{Address, Formality, Markers, Rule, StyleGuide};
pub use unit::{Origin, Provenance, Unit};
