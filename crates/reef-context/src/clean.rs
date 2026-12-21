//! Text that has passed `lunarlight-redact`, and the one way to make it.
//!
//! Every text an engine is given is a [`Clean`], and this module is the only
//! place that makes one: by running the project's redactor over it, while a
//! payload is assembled or through [`Clean::of`]. A type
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
/// through the redactor.
///
/// ```compile_fail
/// let clean = reef_context::Clean(String::from("anything"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Clean(String);

impl Clean {
    /// `text` after `redactor` read it: for what an engine is sent besides a
    /// payload, such as an earlier translation it reviews.
    #[must_use]
    pub fn of(text: &str, redactor: &Redactor) -> Self {
        Self(redactor.text(text).into_owned())
    }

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
/// redacted before they were weighed, and what was found in the whole of a
/// file a snippet was cut from.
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

    /// `text`, the whole of a file, redacted whole, so that a credential that
    /// begins before a snippet or ends after it is found all the same.
    pub(crate) fn file(&mut self, text: &str) -> CleanFile {
        let redacted = self.redactor.text_reported(text, &mut self.found.report);
        CleanFile {
            lines: numbered(text, &redacted),
        }
    }

    /// What was removed.
    pub(crate) fn finish(self) -> Redactions {
        self.found
    }
}

/// A file after the redactor read all of it, by the lines of the file as it
/// was. A snippet is only ever cut from this.
pub(crate) struct CleanFile {
    /// One text per line of the original file. Where the redactor took out
    /// several lines, the first holds what is left of them and the others are
    /// empty, so that every line keeps its number.
    lines: Vec<String>,
}

impl CleanFile {
    /// The lines `from` to `to`, both counted from one, as far as the file
    /// has them, with the number of the first. `None` where it has none.
    pub(crate) fn window(&self, from: u32, to: u32) -> Option<(u32, Clean)> {
        let numbered = (1..).zip(&self.lines);
        let shown: Vec<(u32, &String)> = numbered
            .filter(|(number, _)| (from..=to).contains(number))
            .collect();
        let (first, _) = shown.first()?;
        let lines: Vec<&str> = shown.iter().map(|(_, line)| line.as_str()).collect();
        Some((*first, Clean(lines.join("\n"))))
    }
}

/// The lines of `redacted` set against those of `original`, which it is with
/// some spans replaced by a marker. A line that is unchanged is itself; a
/// changed one stands for the original lines up to the next line the two
/// share again, and those after its first are left empty.
///
/// The numbers can only be wrong, never the text: every line comes from
/// `redacted`.
fn numbered(original: &str, redacted: &str) -> Vec<String> {
    let original: Vec<&str> = original.lines().collect();
    let redacted: Vec<&str> = redacted.lines().collect();
    let mut lines = vec![String::new(); original.len()];
    let mut at = 0;
    let mut rest = redacted.iter().peekable();
    while let Some(line) = rest.next() {
        if let Some(slot) = lines.get_mut(at) {
            (*line).clone_into(slot);
        }
        let same = original.get(at) == Some(line);
        at += 1;
        if !same {
            let next = rest.peek().copied();
            let rejoined = (at..original.len()).find(|later| original.get(*later) == next);
            at = rejoined.unwrap_or(at);
        }
    }
    lines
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
