//! Lossless readers and writers, one module per catalog format.
//!
//! [`format`] gives the [`Format`] of a `[[catalog]]`, and [`places`] its files.
//!
//! To add a format:
//!
//! 1. Write its module, with a type that implements [`Format`].
//! 2. Add it to [`FORMATS`].
//! 3. Put real files in `tests/corpus/`, under the format's name in
//!    `reef.toml`, and give `golden::check` the path that leads to them.
//!
//! What formats share is in [`json`], which is JSON that keeps every byte, and
//! [`Edits`], for a parser that says where in the text things are. Documents,
//! whose messages are their blocks, share how a block is read as a message
//! with what is kept in it, and how a new text is laid out and read again.

#![forbid(unsafe_code)]

mod document;
mod edits;
mod email;
mod fastlane;
mod format;
mod front;
mod icu_json;
pub mod json;
mod markdown;
mod places;
mod segment;

pub use edits::Edits;
pub use format::{Change, Counted, Error, File, Format, Limit};
pub use places::{Place, places};
use reef_model::FormatId;

/// Every format there is a reader for, a family to a comment, so that formats
/// added side by side do not touch each other's lines.
pub const FORMATS: &[(FormatId, &dyn Format)] = &[
    // Laravel.
    // JavaScript.
    (FormatId::IcuJson, &icu_json::IcuJson),
    // gettext and XLIFF.
    // Mobile.
    // Content and store listings.
    (FormatId::Markdown, &markdown::Markdown),
    (FormatId::Email, &email::Email),
    (FormatId::Fastlane, &fastlane::Fastlane),
];

/// The format that `reef.toml` calls `id`, once Reef reads it.
#[must_use]
pub fn format(id: FormatId) -> Option<&'static dyn Format> {
    FORMATS
        .iter()
        .find(|(named, _)| *named == id)
        .map(|(_, format)| *format)
}
