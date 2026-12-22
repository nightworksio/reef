//! The store's messages, written into a catalog's file.

use std::collections::BTreeMap;

use reef_formats::{Change, Error, File, Format};
use reef_model::{Entry, Key, Locale};

use crate::Stored;

/// The text of `file` with the messages in `locale` made what `stored`
/// holds, and every other byte as it was: the export of `store` truth.
///
/// A message the store holds otherwise is written, keeping the state and the
/// references the file gives it; one the file has and the store does not is
/// taken out; and a file that already says what the store holds is answered
/// as it is, the same bytes. A file not made yet is exported from what
/// [`Format::start`] makes of its source.
///
/// # Errors
///
/// The file is not in its format, or the format cannot write a message.
pub fn export(
    format: &dyn Format,
    file: &File<'_>,
    locale: &Locale,
    stored: &Stored,
) -> Result<String, Error> {
    let catalogs = format.read(file)?;
    let entries: BTreeMap<&Key, &Entry> = catalogs
        .iter()
        .filter(|catalog| catalog.locale == *locale)
        .flat_map(|catalog| &catalog.entries)
        .map(|entry| (&entry.key, entry))
        .collect();
    let mut changes = Vec::new();
    for (key, held) in &stored.messages {
        let there = entries.get(key);
        let same = there.is_some_and(|entry| {
            entry.message == held.message && entry.description == held.description
        });
        if !same {
            let mut entry = held.entry(key.clone());
            if let Some(there) = there {
                entry.state.clone_from(&there.state);
                entry.references.clone_from(&there.references);
            }
            let locale = locale.clone();
            changes.push(Change::Put { locale, entry });
        }
    }
    for key in entries.keys() {
        if !stored.messages.contains_key(*key) {
            let (locale, key) = (locale.clone(), (*key).clone());
            changes.push(Change::Remove { locale, key });
        }
    }
    if changes.is_empty() {
        return Ok(file.text.to_owned());
    }
    format.write(file, &changes)
}
