//! A project's files put into the store of `store` truth: how it gets its
//! first messages, and those its code came to need since.

use std::collections::BTreeSet;

use lunarlight_clock::Clock;
use lunarlight_files::Files;
use lunarlight_store::Kv;
use reef_config::Config;
use reef_model::Key;
use reef_workflow::{Change, Ledger as _, Sheet, Sidecars};

use crate::catalogs::{CatalogFile, Family, catalogs, text};
use crate::merge::{Holding, says_the_same};
use crate::stand::{Stand, is_copied, is_of};
use crate::synced::Failure;
use crate::{Held, Sheets, Space, StoreLedger, Stored};

/// What came of an import.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// Each sheet that was read, in the order they were taken.
    pub sheets: Vec<ImportedSheet>,
    /// Each sheet that was not imported, with why. What was written of it
    /// stays, and the next import goes on from there.
    pub failed: Vec<(Sheet, String)>,
}

/// What came of one sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedSheet {
    /// The sheet.
    pub sheet: Sheet,
    /// The messages written into the store.
    pub written: Vec<Key>,
    /// The messages of the source language that its file has no more, taken
    /// out of the store.
    pub removed: Vec<Key>,
    /// The translations the store has otherwise than the file: the store's
    /// stay.
    pub left: Vec<Key>,
    /// The keys only someone can decide where they stand, each with what is
    /// in conflict: they are not imported.
    pub undecided: Vec<String>,
}

/// Puts what the files of the project `config` configures hold into the store
/// `kv`, in `space`, at the time `clock` tells. Its files are those at
/// `paths`, reached through `files`.
///
/// - The source language is taken as its files have it, changes and removals
///   too: it is written with the code, and nobody edits it in the store. A
///   file that holds no message is passed over, and empties nothing.
/// - A translation the store has not is added. One it has otherwise stays as
///   it is, as somebody may have written it there since.
/// - Where a translation stands goes with it, as its sidecar and its file say
///   ([`Ledger`](reef_workflow::Ledger)), where the store has no record of it
///   and the record is of the text that is there. A text nothing is recorded of
///   is `untracked`.
///
/// The messages of a sheet are written before their record, so an import that
/// was stopped between the two leaves texts that are `untracked`, and the next
/// one writes their record.
pub async fn import<F: Files, K: Kv>(
    config: &Config,
    (files, kv, space): (&F, &K, &Space),
    paths: &[String],
    clock: &impl Clock,
) -> Imported {
    let import = Import {
        config,
        files,
        sheets: Sheets::new(kv, space.clone()),
        ledger: StoreLedger::new(kv, space.clone()),
        clock,
    };
    let mut imported = Imported::default();
    for mut family in catalogs(config, paths) {
        if let Err(unread) = family.beside(files).await {
            let sheet = family.source.sheet;
            imported.failed.push((sheet, unread.to_string()));
            continue;
        }
        let Family {
            source,
            translations,
            ..
        } = family;
        let mut messages = Stored::default();
        for (at, file) in std::iter::once(&source).chain(&translations).enumerate() {
            let came = if at == 0 {
                import.source(file, &mut messages).await
            } else {
                import.translation(file, &messages).await
            };
            match came {
                Ok(sheet) => imported.sheets.push(sheet),
                Err(failure) => {
                    imported.failed.push((file.sheet.clone(), failure.why));
                    if failure.away {
                        return imported;
                    }
                }
            }
        }
    }
    imported
}

/// What an import reads and writes through.
struct Import<'p, F, K, C> {
    config: &'p Config,
    files: &'p F,
    sheets: Sheets<&'p K>,
    ledger: StoreLedger<&'p K>,
    clock: &'p C,
}

impl<F: Files, K: Kv, C: Clock> Import<'_, F, K, C> {
    /// Makes the store hold what the file of the source language does, and
    /// `messages` what that is.
    async fn source(
        &self,
        file: &CatalogFile<'_>,
        messages: &mut Stored,
    ) -> Result<ImportedSheet, Failure> {
        let sheet = &file.sheet;
        let text = text(self.files, &sheet.path).await?.unwrap_or_default();
        let entries = file.read(&text)?;
        let held = entries
            .iter()
            .map(|(key, one)| (key.clone(), Held::of(one)));
        messages.messages = held.collect();
        let mut came = ImportedSheet::of(sheet);
        if messages.messages.is_empty() {
            return Ok(came);
        }
        let edits = self.sheets.read(sheet).await?.edits(messages);
        self.sheets.write(sheet, &edits).await?;
        for edit in edits {
            let to = if edit.now.is_some() {
                &mut came.written
            } else {
                &mut came.removed
            };
            to.push(edit.key);
        }
        Ok(came)
    }

    /// Adds what the store has not of the file of a translation, whose source
    /// holds `source`.
    async fn translation(
        &self,
        file: &CatalogFile<'_>,
        source: &Stored,
    ) -> Result<ImportedSheet, Failure> {
        let sheet = &file.sheet;
        let mut came = ImportedSheet::of(sheet);
        let Some(text) = text(self.files, &sheet.path).await? else {
            return Ok(came);
        };
        let sidecars = Sidecars::new(self.config.states.dir.clone(), self.files);
        let kept = sidecars.read(sheet).await?;
        let mut entries = file.read(&text)?;
        entries.retain(|key, entry| !is_copied(&kept, key, entry));
        let table = file.files.states.clone().or_else(|| file.format.states());
        let judge = Stand {
            config: self.config,
            file,
            table: table.as_ref(),
            source,
            store: Holding::default(),
            clock: self.clock,
        };
        let (standings, undecided) = judge.stands(&entries, &kept);
        came.undecided = undecided.values().map(ToString::to_string).collect();
        let stored = self.sheets.read(sheet).await?;
        let ledger = self.ledger.read(sheet).await?;
        let mut holds = stored.clone();
        let mut moves = Vec::new();
        for (key, entry) in entries {
            if undecided.contains_key(&key) {
                continue;
            }
            let held = Held::of(&entry);
            let there = stored.messages.get(&key);
            if there.is_some() && !says_the_same(there, Some(&held)) {
                came.left.push(key);
                continue;
            }
            let stands = standings.get(&key).filter(|one| is_of(Some(one), &held));
            if ledger.of(&key).is_empty() {
                moves.extend(stands.map(|stands| Change {
                    key: key.clone(),
                    was: Vec::new(),
                    now: Some(stands.clone()),
                }));
            }
            holds.messages.insert(key, held);
        }
        let edits = stored.edits(&holds);
        self.sheets.write(sheet, &edits).await?;
        self.ledger.write(sheet, &moves).await?;
        let edited = edits.into_iter().map(|edit| edit.key);
        let written = edited.chain(moves.into_iter().map(|change| change.key));
        let written: BTreeSet<Key> = written.collect();
        came.written = written.into_iter().collect();
        Ok(came)
    }
}

impl ImportedSheet {
    /// A sheet nothing came of.
    fn of(sheet: &Sheet) -> Self {
        Self {
            sheet: sheet.clone(),
            written: Vec::new(),
            removed: Vec::new(),
            left: Vec::new(),
            undecided: Vec::new(),
        }
    }
}
