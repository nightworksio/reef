//! A catalog, as it was read.

use crate::{Key, Locale, Message, State};

/// The messages one file holds for one locale. A file that holds several
/// locales, such as an `.xcstrings`, is several catalogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    /// The file, from the project's root, with `/` between its parts.
    pub path: String,
    /// The language of its messages.
    pub locale: Locale,
    /// What the file's name or module puts before each key, where the format
    /// does that: `auth` for Laravel's `lang/en/auth.php`, and `tax::page` for
    /// a module's.
    pub namespace: Option<String>,
    /// Its messages, in the file's order. A key the file lists without a
    /// translation has no entry.
    pub entries: Vec<Entry>,
}

/// One message of a catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its key, with the catalog's namespace.
    pub key: Key,
    /// Its text.
    pub message: Message,
    /// What the catalog tells translators about it: a comment in PO, the
    /// `@key` description in ARB, a note in XLIFF.
    pub description: Option<String>,
    /// Its state, where the format keeps one (PO, XLIFF).
    pub state: Option<State>,
}
