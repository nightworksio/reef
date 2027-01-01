//! What a catalog format does.

use std::collections::BTreeMap;
use std::fmt;

use lunarlight_lines::{Ends, line_of};
use reef_model::{Catalog, CatalogFiles, Entry, Key, Locale, StateMap};

use crate::{Library, Order, Place};

/// A format Reef reads and writes.
///
/// It keeps nothing between two calls: [`write`](Format::write) reads the text
/// it changes again, so it changes what is there now.
pub trait Format: Sync {
    /// The catalogs of a file: one, or one for each language it holds.
    ///
    /// A format that puts a message in several places, as i18next does with
    /// `_one` and `_other`, answers one entry with variants.
    ///
    /// # Errors
    ///
    /// When the text is not in this format.
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error>;

    /// A file without messages, for a language that has none yet. Its messages
    /// are then written into it.
    fn empty(&self, source: &Locale, locale: &Locale) -> String;

    /// The file's text with `changes` made, in turn, and every other byte as it
    /// was. A new message is written in the file's own style, in its order
    /// where its keys are sorted, and last where they are not.
    ///
    /// # Errors
    ///
    /// When the text is not in this format, or when one of the changes cannot
    /// be written. Then none is.
    fn write(&self, file: &File<'_>, changes: &[Change]) -> Result<String, Error> {
        self.write_in(file, changes, Order::default())
    }

    /// As [`write`](Format::write), with a new message put beside what it is
    /// beside in the source, whose keys have this `order`, where the file has
    /// any of them. A format that has an order of its own, as a String Catalog
    /// and a document have, takes no other.
    ///
    /// # Errors
    ///
    /// As [`write`](Format::write) says.
    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error>;

    /// What the file holds that is not read as a message, and that a write
    /// keeps as it is, for a check to name. Nothing, for most formats.
    ///
    /// # Errors
    ///
    /// When the text is not in this format.
    fn kept(&self, file: &File<'_>) -> Result<Vec<Kept>, Error> {
        self.read(file).map(|_| Vec::new())
    }

    /// The file for `locale` before any of its messages is written, made from
    /// the file of the source language. Most formats start
    /// [`empty`](Format::empty). A document, whose messages are its blocks in
    /// their places, starts as a copy of its source, in which each block is
    /// then written.
    fn start(&self, source: &File<'_>, locale: &Locale) -> String {
        self.empty(&source.place.locale, locale)
    }

    /// How long the message `key` of `file` may be, where the place it goes
    /// says so, as an app store does for each field of a listing. The checks
    /// hold a translation to it.
    fn limit(&self, _file: &File<'_>, _key: &Key) -> Option<Limit> {
        None
    }

    /// The files that the one at `place` is read and written with, by their
    /// paths from the project's root, for [`Place::hold`]. None, for most
    /// formats: a file says all there is to know of it.
    fn beside(&self, _place: &Place) -> Vec<String> {
        Vec::new()
    }

    /// How the states the format keeps are mapped to the workflow's, unless a
    /// catalog sets its own. None for a format that keeps no state.
    fn states(&self) -> Option<StateMap> {
        None
    }

    /// What the library that shows the messages of `file`, which is in the
    /// source language, finds wrong with it, beside what the checks find.
    /// Nothing, for most formats.
    ///
    /// # Errors
    ///
    /// When the text is not in this format.
    fn faults(&self, _file: &File<'_>) -> Result<Vec<Faulty>, Error> {
        Ok(Vec::new())
    }

    /// What holds a translation of each message of `file`, which is in the
    /// source language, to what the library that shows it asks. The checks hold
    /// one to it before it is written. Nothing, for most formats.
    ///
    /// # Errors
    ///
    /// When the text is not in this format.
    fn libraries(&self, _file: &File<'_>) -> Result<BTreeMap<Key, Library>, Error> {
        Ok(BTreeMap::new())
    }
}

/// Something the library that shows a message finds wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// What it is wrong with.
    pub kind: FaultKind,
    /// What is wrong, in a sentence without its full stop.
    pub what: String,
}

/// What a [`Fault`] is wrong with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultKind {
    /// An argument: how it is declared, or how the message writes it.
    Argument,
    /// The message itself, or what the settings say of it.
    Message,
}

/// A [`Fault`], where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Faulty {
    /// The file, from the project's root.
    pub path: String,
    /// The message, or the group of them, by its whole key.
    pub key: Key,
    /// What is wrong.
    pub fault: Fault,
}

/// Something in a file that is no message, and that Reef keeps as it is: a
/// value that PHP works out when it runs, or a key that is written twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// The line it is on, counted from one.
    pub line: usize,
    /// The key it is at, where it has one.
    pub key: Option<Key>,
    /// What it is, and why it is not read.
    pub what: String,
}

/// How long a message may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    /// The most it may be.
    pub most: usize,
    /// What is counted.
    pub counted: Counted,
}

impl Limit {
    /// At most `most` characters.
    #[must_use]
    pub const fn characters(most: usize) -> Self {
        Self {
            most,
            counted: Counted::Characters,
        }
    }

    /// At most `most` bytes of UTF-8, as the App Store counts its keywords.
    #[must_use]
    pub const fn bytes(most: usize) -> Self {
        Self {
            most,
            counted: Counted::Bytes,
        }
    }

    /// Whether `text` is longer than it may be.
    #[must_use]
    pub fn exceeded(&self, text: &str) -> bool {
        let length = match self.counted {
            Counted::Characters => text.chars().count(),
            Counted::Bytes => text.len(),
        };
        length > self.most
    }
}

/// What a [`Limit`] counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    /// Code points of Unicode. No store says how it counts what a reader sees as
    /// one and is written with several, so none is counted for less.
    Characters,
    /// Bytes of UTF-8.
    Bytes,
}

/// One file of a `[[catalog]]`, and all that is known about it.
#[derive(Debug, Clone, Copy)]
pub struct File<'f> {
    /// The `[[catalog]]`, with what it sets for its files.
    pub files: &'f CatalogFiles,
    /// Where the file is, and what its path says.
    pub place: &'f Place,
    /// The project's source language. A PO file does not say which that is,
    /// and its keys are written in it.
    pub source: &'f Locale,
    /// What it holds. Whoever reads the file decodes it, and encodes it the
    /// same way when it is written. A byte order mark is part of the text.
    pub text: &'f str,
}

/// One change to a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The message is this, and it is new when its key is. What the format has
    /// no place for, such as a state in JSON, is left out.
    ///
    /// A new message in a file that holds its source text too, as XLIFF and PO
    /// do, comes after a change that puts the source.
    Put {
        /// The language of the message.
        locale: Locale,
        /// The message.
        entry: Entry,
    },
    /// The language no longer has the message. A file with several languages
    /// drops the key when none of them has it. A key that is not there is no
    /// error.
    Remove {
        /// The language.
        locale: Locale,
        /// The message's key.
        key: Key,
    },
}

/// Why a file could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The text is not in the format.
    Syntax {
        /// The line, counted from one.
        line: usize,
        /// What is wrong there.
        what: String,
    },
    /// A file that it is read with is missing, or cannot be read.
    Beside {
        /// That file, from the project's root.
        path: String,
        /// What is wrong with it.
        why: String,
    },
    /// Reef only reads this kind of file.
    ReadOnly,
    /// The file cannot hold a message.
    Refused {
        /// The message's key.
        key: Key,
        /// Why not.
        why: String,
    },
}

impl Error {
    /// The text is wrong at this byte.
    #[must_use]
    pub fn at(text: &str, byte: usize, what: impl Into<String>) -> Self {
        Self::Syntax {
            line: line_of(text, Ends::Newline, byte),
            what: what.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { line, what } => write!(f, "line {line}: {what}"),
            Self::Beside { path, why } => {
                write!(f, "it is read with `{path}`, and that {why}")
            }
            Self::ReadOnly => f.write_str("Reef reads this kind of file, and does not write it"),
            Self::Refused { key, why } => write!(f, "`{key}` cannot be written: {why}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_says_what_is_wrong_and_where() {
        let text = "a\nb\nc";
        assert_eq!(Error::at(text, 0, "no").to_string(), "line 1: no");
        assert_eq!(Error::at(text, 1, "no").to_string(), "line 1: no");
        assert_eq!(Error::at(text, 2, "no").to_string(), "line 2: no");
        assert_eq!(
            Error::ReadOnly.to_string(),
            "Reef reads this kind of file, and does not write it"
        );
        let beside = Error::Beside {
            path: "a/en.toml".to_owned(),
            why: "is not there".to_owned(),
        };
        assert_eq!(
            beside.to_string(),
            "it is read with `a/en.toml`, and that is not there"
        );
        let refused = Error::Refused {
            key: Key::new("a.b"),
            why: "it is full".to_owned(),
        };
        assert_eq!(refused.to_string(), "`a.b` cannot be written: it is full");
    }
}
