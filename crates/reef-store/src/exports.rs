//! Every catalog of a project, exported from its store: what `reef publish`
//! commits.

use std::collections::BTreeMap;
use std::sync::Arc;

use lunarlight_store::Kv;
use reef_config::Config;
use reef_workflow::{Kept, Ledger as _, Reads};

use crate::catalogs::text;
use crate::synced::Failure;
use crate::{CatalogFile, Family, Sheets, Space, StoreLedger, Stored, catalogs, export};

/// What the store holds of the catalogs of a project, by the path of the file
/// each is exported into.
#[derive(Clone)]
pub struct Exports<'c> {
    config: &'c Config,
    files: BTreeMap<String, Vec<Exported<'c>>>,
}

/// Which files it has alone: what a project's texts are is not for a log.
impl std::fmt::Debug for Exports<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let files: Vec<&String> = self.files.keys().collect();
        let mut exports = f.debug_struct("Exports");
        exports.field("files", &files).finish_non_exhaustive()
    }
}

/// A sheet of the store, and the file it is exported into.
#[derive(Clone)]
struct Exported<'c> {
    file: CatalogFile<'c>,
    stored: Stored,
    /// Where its messages stand.
    record: Kept,
    origin: Arc<Origin<'c>>,
}

/// The catalog in the source language a sheet's is of.
struct Origin<'c> {
    file: CatalogFile<'c>,
    /// What it holds in the checkout, which a new file starts from.
    text: String,
    stored: Stored,
}

impl<'c> Exports<'c> {
    /// What the store `kv` holds, in `space`, of the catalogs of the project
    /// `config` configures, whose files are those at `paths`, read through
    /// `files`. A catalog the store holds nothing of is passed over: its file is
    /// never emptied.
    ///
    /// # Errors
    ///
    /// Why a file could not be read, or the store.
    pub async fn read<F: Reads, K: Kv>(
        config: &'c Config,
        (files, kv, space): (&F, &K, &Space),
        paths: &[String],
    ) -> Result<Self, String> {
        let read = Self::exported(config, (files, kv, space), paths).await;
        let files = read.map_err(|failure| failure.why)?;
        Ok(Self { config, files })
    }

    async fn exported<F: Reads, K: Kv>(
        config: &'c Config,
        (files, kv, space): (&F, &K, &Space),
        paths: &[String],
    ) -> Result<BTreeMap<String, Vec<Exported<'c>>>, Failure> {
        let sheets = Sheets::new(kv, space.clone());
        let ledger = StoreLedger::new(kv, space.clone());
        let mut exported: BTreeMap<String, Vec<Exported<'c>>> = BTreeMap::new();
        for mut family in catalogs(config, paths) {
            family.beside(files).await?;
            let Family {
                source,
                translations,
                ..
            } = family;
            let origin = Arc::new(Origin {
                text: text(files, &source.sheet.path).await?.unwrap_or_default(),
                stored: sheets.read(&source.sheet).await?,
                file: source.clone(),
            });
            for file in std::iter::once(source).chain(translations) {
                let stored = sheets.read(&file.sheet).await?;
                if stored.messages.is_empty() {
                    continue;
                }
                let record = ledger.read(&file.sheet).await?;
                let origin = Arc::clone(&origin);
                let of = exported.entry(file.sheet.path.clone()).or_default();
                of.push(Exported {
                    file,
                    stored,
                    record,
                    origin,
                });
            }
        }
        Ok(exported)
    }

    /// The path of each file something is exported into.
    #[must_use]
    pub fn paths(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    /// What the file at `path`, which holds what is `there`, is to hold.
    ///
    /// # Errors
    ///
    /// It does not read, or cannot hold what the store does.
    pub fn make(&self, path: &str, there: Option<&[u8]>) -> Result<Option<Vec<u8>>, String> {
        let there = there.map(|bytes| String::from_utf8(bytes.to_vec()));
        let mut text = there
            .transpose()
            .map_err(|_| "it is not UTF-8 text, which is all Reef writes")?;
        for Exported {
            file,
            stored,
            record,
            origin,
        } in self.files.get(path).into_iter().flatten()
        {
            let from = text.unwrap_or_else(|| origin.file.start(&origin.text, file));
            let made = export(self.config, file, &from, (stored, record), &origin.stored);
            text = Some(made.map_err(|error| error.to_string())?);
        }
        Ok(text.map(String::into_bytes))
    }
}
