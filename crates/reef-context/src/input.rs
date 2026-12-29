//! What a payload is assembled from. Nothing here has been redacted yet.
//!
//! The crate reads no file: the caller hands it the catalogs, the memory, the
//! glossary and the style guide it has read, and the code through [`Code`],
//! which a scan result and the files it names fill.

use std::collections::BTreeMap;
use std::sync::Arc;

use reef_memory::{Glossary, Memory, StyleGuide};
use reef_model::{Catalog, Entry, FormatId, Key, Locale, Usage};

/// The message to translate.
#[derive(Debug, Clone, Copy)]
pub struct Subject<'a> {
    /// The source catalog it is in.
    pub catalog: &'a Catalog,
    /// The format of that catalog, which says how a placeholder is written.
    pub format: FormatId,
    /// The message, in the source language.
    pub entry: &'a Entry,
    /// The language to translate it into.
    pub target: &'a Locale,
    /// The catalog of that language, for how the messages beside it were
    /// translated.
    pub translations: Option<&'a Catalog>,
    /// The most characters a translation may have, where a check sets one.
    pub max_length: Option<u32>,
}

/// What else is known, each where the project has it.
#[derive(Clone, Copy, Default)]
pub struct Material<'a> {
    /// The project's glossary.
    pub glossary: Option<&'a Glossary>,
    /// The style guide of the target language.
    pub style: Option<&'a StyleGuide>,
    /// The memory from the source language into the target language.
    pub memory: Option<&'a Memory>,
    /// Where the code uses the message.
    pub code: Option<&'a dyn Code>,
    /// The screenshots of level 3.
    pub screens: Option<&'a dyn Screens>,
}

/// The code of the project, as a scan saw it.
pub trait Code {
    /// Where the code uses `key`.
    fn usages(&self, key: &Key) -> Vec<Usage>;

    /// The keys the code uses in `file`, in the order of their lines.
    fn keys_in(&self, file: &str) -> Vec<Key>;

    /// The whole text of `file`, where it was read. The whole of it is
    /// redacted before a snippet is cut from it, so that a credential that
    /// begins before the snippet or ends after it is found all the same.
    fn text(&self, file: &str) -> Option<String>;
}

/// A scan's usages and the text of the files they are in: the [`Code`] a
/// caller that has both at hand gives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scanned {
    /// Every usage the scan found.
    pub usages: Vec<Usage>,
    /// The text of each file, by its path from the project's root.
    pub files: BTreeMap<String, String>,
}

impl Code for Scanned {
    fn usages(&self, key: &Key) -> Vec<Usage> {
        let usages = self.usages.iter().filter(|usage| usage.key == *key);
        usages.cloned().collect()
    }

    fn keys_in(&self, file: &str) -> Vec<Key> {
        let mut found: Vec<&Usage> = self
            .usages
            .iter()
            .filter(|usage| usage.file == file)
            .collect();
        found.sort_by_key(|usage| usage.line);
        let mut keys: Vec<Key> = Vec::new();
        for usage in found {
            if !keys.contains(&usage.key) {
                keys.push(usage.key.clone());
            }
        }
        keys
    }

    fn text(&self, file: &str) -> Option<String> {
        self.files.get(file).cloned()
    }
}

/// Screenshots of messages in the running app: level 3, which
/// `reef screenshots` takes.
pub trait Screens {
    /// The screenshot of `key`, shown in `locale`, if one was taken.
    fn screenshot(&self, key: &Key, locale: &Locale) -> Option<Screenshot>;
}

/// A screenshot, by where it is kept. The image itself is not text and does
/// not pass the redactor: whoever captures it decides what may be on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screenshot {
    /// The hash it is kept under in `.reef/screens/` or the store.
    pub digest: String,
    /// What kind of image it is, such as `image/png`.
    pub media_type: String,
    /// Its bytes, only where an engine is to be sent it.
    pub bytes: Option<Arc<[u8]>>,
}
