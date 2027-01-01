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
//! [`Edits`], for a parser that says where in the text things are. What the
//! checks and the engines hold a message to by its format is in
//! [`placeholders`], how it writes its placeholders, and [`plurals`], which
//! plurals its library chooses between. XML is read
//! with `lunarlight-xml`, which says where each part of it is. Documents, whose
//! messages are their blocks, share how a block is read as a message
//! with what is kept in it, and how a new text is laid out and read again.

#![forbid(unsafe_code)]

mod android;
mod arb;
mod document;
mod edits;
mod email;
mod fastlane;
mod format;
mod front;
mod i18next;
mod icu_json;
pub mod json;
mod laravel;
mod laravel_json;
mod laravel_php;
mod lunarlight;
mod markdown;
mod order;
mod pieces;
pub mod placeholders;
mod places;
pub mod plurals;
mod po;
mod segment;
mod strings;
mod stringsdict;
mod vue_i18n;
mod xcstrings;
mod xliff;
mod xml;

pub use edits::Edits;
pub use format::{Change, Counted, Error, Fault, FaultKind, Faulty, File, Format, Kept, Limit};
pub use lunarlight::Library;
pub use order::{Beside, Order};
pub use places::{Place, places};
use reef_model::FormatId;

/// Every format there is a reader for, a family to a comment, so that formats
/// added side by side do not touch each other's lines.
pub const FORMATS: &[(FormatId, &dyn Format)] = &[
    // Laravel.
    (FormatId::LaravelPhp, &laravel_php::LaravelPhp),
    (FormatId::LaravelJson, &laravel_json::LaravelJson),
    // JavaScript.
    (FormatId::I18next, &i18next::I18next),
    (FormatId::VueI18n, &vue_i18n::VueI18n),
    (FormatId::IcuJson, &icu_json::IcuJson),
    // gettext and XLIFF.
    (FormatId::Po, &po::Po),
    (FormatId::Xliff, &xliff::Xliff),
    // Mobile.
    (FormatId::Android, &android::Android),
    (FormatId::Xcstrings, &xcstrings::Xcstrings),
    (FormatId::Arb, &arb::Arb),
    (FormatId::Strings, &strings::Strings),
    (FormatId::Stringsdict, &stringsdict::Stringsdict),
    // Content and store listings.
    (FormatId::Markdown, &markdown::Markdown),
    (FormatId::Email, &email::Email),
    (FormatId::Fastlane, &fastlane::Fastlane),
    // Rust.
    (FormatId::Lunarlight, &lunarlight::Lunarlight),
];

/// The format that `reef.toml` calls `id`, once Reef reads it.
#[must_use]
pub fn format(id: FormatId) -> Option<&'static dyn Format> {
    FORMATS
        .iter()
        .find(|(named, _)| *named == id)
        .map(|(_, format)| *format)
}
