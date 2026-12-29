//! The store's messages, written into a catalog's file.

use reef_formats::Error;

use crate::catalogs::Wanted;
use crate::{CatalogFile, Stored};

/// The text of `file`, which holds `text`, with its messages made what
/// `stored` holds, and every other byte as it was: the export of `store`
/// truth.
///
/// A message the store holds otherwise is written, keeping the state and the
/// references the file gives it; one the file has and the store does not is
/// taken out; and a file that already says what the store holds is answered
/// as it is, the same bytes. A file not made yet is exported from what
/// [`CatalogFile::start`] makes of its source. A new message in a file that
/// keeps its source's text beside each translation, as XLIFF does, comes with
/// its source's, of `source`, the sheet in the source language.
///
/// # Errors
///
/// The file is not in its format, or the format cannot write a message.
pub fn export(
    file: &CatalogFile<'_>,
    text: &str,
    stored: &Stored,
    source: &Stored,
) -> Result<String, Error> {
    let entries = file.read(text)?;
    let mut wanted = Vec::new();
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
            wanted.push(Wanted {
                key: key.clone(),
                entry: Some(entry),
            });
        }
    }
    let gone = entries.into_keys();
    let gone = gone.filter(|key| !stored.messages.contains_key(key));
    wanted.extend(gone.map(|key| Wanted { key, entry: None }));
    file.write(text, &wanted, source)
}
