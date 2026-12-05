//! Text that has passed `lunarlight-redact`, and the one way to make it.
//!
//! Every text an engine is given is a [`Clean`], and this module is the only
//! place that makes one: by running the project's redactor over it. A type
//! that holds texts only as `Clean`, besides numbers and Reef's own words, has
//! nothing in it that was not redacted. The types of [`crate::payload`] are
//! such types, and they are `#[non_exhaustive]`, so no other crate can build
//! one by hand either.

use std::fmt;

use lunarlight_redact::{Redactor, Report};
use serde::Serialize;

/// Text that has passed `lunarlight-redact`.
///
/// It has no `From`, no `Default` and no `Deserialize`: the only way to one is
/// through the redactor, while a payload is assembled.
///
/// ```compile_fail
/// let clean = reef_context::Clean(String::from("anything"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Clean(String);

impl Clean {
    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Clean {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What the redactor removed while a payload was assembled, without the
/// values: the rules that fired, and whether one fired in the message itself.
///
/// It counts the parts the budget dropped afterwards too, because they were
/// redacted before they were weighed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Redactions {
    /// Which rule fired, and how often.
    pub report: Report,
    /// Whether the message to translate lost something. An engine that is
    /// sent it translates what is left, so the caller may rather hand it to a
    /// person.
    pub message: bool,
}

/// A redactor at work on one payload.
pub(crate) struct Redaction<'r> {
    redactor: &'r Redactor,
    found: Redactions,
}

impl<'r> Redaction<'r> {
    pub(crate) fn new(redactor: &'r Redactor) -> Self {
        Self {
            redactor,
            found: Redactions::default(),
        }
    }

    /// `text`, redacted.
    pub(crate) fn clean(&mut self, text: &str) -> Clean {
        Clean(
            self.redactor
                .text_reported(text, &mut self.found.report)
                .into_owned(),
        )
    }

    /// A text of the message itself, redacted, noting when that took
    /// something out.
    pub(crate) fn message(&mut self, text: &str) -> Clean {
        let clean = self.clean(text);
        self.found.message |= clean.0 != text;
        clean
    }

    /// What was removed.
    pub(crate) fn finish(self) -> Redactions {
        self.found
    }
}

/// Text for an engine, written out from a [`Payload`](crate::Payload) by
/// [`render`](crate::render). Made of [`Clean`] texts and Reef's own words,
/// so it can be sent as it is.
///
/// ```compile_fail
/// let rendered = reef_context::Rendered(String::from("anything"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rendered(String);

impl Rendered {
    /// Only a rendering makes one, from what a payload holds.
    pub(crate) fn of(text: String) -> Self {
        Self(text)
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Rendered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
