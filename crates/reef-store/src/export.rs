//! The store's messages, written into a catalog's file.

use reef_config::Config;
use reef_formats::Error;
use reef_model::{Entry, StateMap};
use reef_workflow::{Flow, Kept, Standing, StateTable as _};

use crate::catalogs::Wanted;
use crate::stand::is_of;
use crate::{CatalogFile, Stored};

/// The text of `file`, which holds `text`, with its messages made what
/// `stored` holds, and every other byte as it was: the export of `store`
/// truth in the project `config` configures.
///
/// A message the store holds otherwise is written, keeping the references the
/// file gives it; one the file has and the store does not is taken out; and a file that already says what the store holds is answered
/// as it is, the same bytes. A file not made yet is exported from what
/// [`CatalogFile::start`] makes of its source. A new message in a file that
/// keeps its source's text beside each translation, as XLIFF does, comes with
/// its source's, of `source`, the sheet in the source language.
///
/// A file that says states says of a translation the one its `record` has. A
/// text the file does not hold yet, and that nothing is recorded of, is
/// `untracked`: what the file said of the text before it is not said of this
/// one, which nobody is known to have looked at. A text the file holds already
/// keeps what the file says, where nothing is recorded of it.
///
/// # Errors
///
/// The file is not in its format, or the format cannot write a message.
pub fn export(
    config: &Config,
    file: &CatalogFile<'_>,
    text: &str,
    (stored, record): (&Stored, &Kept),
    source: &Stored,
) -> Result<String, Error> {
    let entries = file.read(text)?;
    // Where a message in the source language stands is nobody's to say.
    let translation = file.sheet.locale.canonical() != file.source.canonical();
    let table = file.files.states.clone().or_else(|| file.format.states());
    let table = table.filter(|_| translation);
    let flow = Flow::of(config, &file.sheet.locale);
    let mut wanted = Vec::new();
    for (key, held) in &stored.messages {
        let there = entries.get(key);
        let same = there.is_some_and(|entry| {
            entry.message == held.message && entry.description == held.description
        });
        let text = there.is_some_and(|entry| entry.message == held.message);
        let says = there.and_then(|entry| entry.state.as_ref());
        let stands = record.standings.get(key);
        let stands = stands.filter(|stands| is_of(Some(stands), held));
        let state = match (&table, stands) {
            (Some(_), Some(Standing { state, .. })) => Some(state),
            (Some(_), None) if !text => Some(&flow.workflow().untracked),
            _ => says,
        };
        // A file that is silent on a text says nothing of it that is recorded.
        let agrees = |table: &StateMap| state.is_none_or(|state| table.says(state, says));
        if !same || !table.as_ref().is_none_or(agrees) {
            let entry = Entry {
                state: state.cloned(),
                references: there.map_or_else(Vec::new, |entry| entry.references.clone()),
                ..held.entry(key.clone())
            };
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
