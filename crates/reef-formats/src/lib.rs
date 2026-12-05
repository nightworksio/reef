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
//! Only public files go in `tests/corpus/`. `just corpus <directory>` holds
//! every format to the same tests on a project's own files, where they are:
//! `golden::elsewhere` names the paths a format's files have in a project.
//!
//! What formats share is in [`json`], which is JSON that keeps every byte, and
//! [`Edits`], for a parser that says where in the text things are.

#![forbid(unsafe_code)]

mod edits;
mod format;
mod icu_json;
pub mod json;
mod laravel;
mod laravel_json;
mod laravel_php;
mod places;

pub use edits::Edits;
pub use format::{Change, Error, File, Format, Kept};
pub use places::{Place, places};
use reef_model::FormatId;

/// Every format there is a reader for, a family to a comment, so that formats
/// added side by side do not touch each other's lines.
pub const FORMATS: &[(FormatId, &dyn Format)] = &[
    // Laravel.
    (FormatId::LaravelPhp, &laravel_php::LaravelPhp),
    (FormatId::LaravelJson, &laravel_json::LaravelJson),
    // JavaScript.
    (FormatId::IcuJson, &icu_json::IcuJson),
    // gettext and XLIFF.
    // Mobile.
    // Content and store listings.
];

/// The format that `reef.toml` calls `id`, once Reef reads it.
#[must_use]
pub fn format(id: FormatId) -> Option<&'static dyn Format> {
    FORMATS
        .iter()
        .find(|(named, _)| *named == id)
        .map(|(_, format)| *format)
}
