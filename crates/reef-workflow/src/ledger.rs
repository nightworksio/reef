//! Where the record of each translation's standing is kept: the port, and
//! the state sidecars that serve it in `files` mode.

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::slice;

use lunarlight_files::{Below, Files, FilesError, Kept as Written};
use lunarlight_shown::Shown;
use reef_model::{Catalog, Key, Locale};

use crate::Standing;
use crate::reads::Reads;
use crate::sidecar::{Sidecar, SidecarError};

/// The most bytes of a sidecar that are read: a few hundred thousand
/// records, and more keys than a catalog has.
const MOST: u64 = 64 << 20;

/// One catalog in one locale: what a record is kept for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sheet {
    /// The catalog's file, from the project's root, with `/` between its
    /// parts.
    pub path: String,
    /// The locale.
    pub locale: Locale,
}

impl Sheet {
    /// The sheet of `catalog`.
    #[must_use]
    pub fn of(catalog: &Catalog) -> Self {
        Self {
            path: catalog.path.clone(),
            locale: catalog.locale.clone(),
        }
    }

    /// Its sidecar's path, in the sidecar directory `dir`: the locale, then
    /// the catalog's own path, so that every sidecar of a locale is in one
    /// directory, which a `CODEOWNERS` line can give to its reviewers.
    ///
    /// # Errors
    ///
    /// The path leads out of the project: a catalog's path that climbs, as
    /// `../en.json` does, is not followed.
    ///
    /// ```
    /// use reef_workflow::Sheet;
    ///
    /// let sheet = Sheet { path: "lang/nl/auth.php".into(), locale: "nl".parse()? };
    /// let sidecar = sheet.sidecar(".reef/state")?;
    /// assert_eq!(sidecar.as_str(), ".reef/state/nl/lang/nl/auth.php.jsonl");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn sidecar(&self, dir: &str) -> Result<Below, lunarlight_files::Error> {
        Below::new(&format!("{dir}/{}/{}.jsonl", self.locale, self.path))
    }
}

/// What is kept for one sheet: where each key stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// The keys with one record.
    pub standings: BTreeMap<Key, Standing>,
    /// The keys with more than one, which two branches each moved and git
    /// merged by keeping both. Each is a conflict until someone chooses.
    pub twice: BTreeMap<Key, Vec<Standing>>,
}

impl Kept {
    /// What is kept for `key`: its standing, each of them for a key kept
    /// twice, and nothing for one that is not there.
    #[must_use]
    pub fn of(&self, key: &Key) -> &[Standing] {
        match self.twice.get(key) {
            Some(twice) => twice,
            None => self.standings.get(key).map_or(&[], slice::from_ref),
        }
    }

    /// The keys of `changes` that do not know what is kept: a change names
    /// what it saw as `was`, and that is not what is there now. A key kept
    /// twice is known only to whoever saw every record of it: one who saw
    /// the key before git merged the other in would overwrite it unseen.
    ///
    /// Changes are taken in turn, so a second change of a key knows what the
    /// first made of it.
    #[must_use]
    pub fn stale(&self, changes: &[Change]) -> Vec<Key> {
        let mut now: BTreeMap<&Key, &[Standing]> = BTreeMap::new();
        let mut stale = Vec::new();
        for change in changes {
            let kept = now.get(&change.key).copied();
            let kept = kept.unwrap_or_else(|| self.of(&change.key));
            if change.was != kept && !stale.contains(&change.key) {
                stale.push(change.key.clone());
            }
            now.insert(&change.key, change.now.as_slice());
        }
        stale
    }

    /// What is kept once `changes` are made, in turn.
    pub fn apply(&mut self, changes: &[Change]) {
        for change in changes {
            self.twice.remove(&change.key);
            match &change.now {
                Some(now) => self.standings.insert(change.key.clone(), now.clone()),
                None => self.standings.remove(&change.key),
            };
        }
    }
}

/// A change to what is kept for one key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The key.
    pub key: Key,
    /// What its writer saw kept for it ([`Kept::of`]): nothing for a key
    /// that was not there, and every record of one that was kept twice. A
    /// write is refused when that is no longer so: someone else moved it in
    /// between.
    pub was: Vec<Standing>,
    /// Where it stands now, none for a key that is no longer kept.
    pub now: Option<Standing>,
}

/// Where the record of each translation's standing is kept: the state
/// sidecars in `files` mode ([`Sidecars`]), the store otherwise.
///
/// A write is made whole or not at all, and only where every change knows
/// what it changes, so that no one's move is overwritten unseen.
pub trait Ledger: Sync {
    /// Why the files or the store could not be reached.
    type Error;

    /// What is kept for `sheet`. Nothing is kept for a sheet never written.
    ///
    /// # Errors
    ///
    /// The record could not be reached, or not read.
    fn read(
        &self,
        sheet: &Sheet,
    ) -> impl Future<Output = Result<Kept, LedgerError<Self::Error>>> + Send;

    /// Makes `changes` to what is kept for `sheet`.
    ///
    /// # Errors
    ///
    /// The record could not be reached or read, or a change does not know
    /// what is kept ([`LedgerError::Stale`]). Then nothing is written.
    fn write(
        &self,
        sheet: &Sheet,
        changes: &[Change],
    ) -> impl Future<Output = Result<(), LedgerError<Self::Error>>> + Send;
}

/// Why a ledger did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError<E> {
    /// The files or the store could not be reached.
    Port(E),
    /// The sheet's record would be outside the project.
    Outside {
        /// The catalog's path.
        path: String,
        /// How it leads there.
        error: lunarlight_files::Error,
    },
    /// What is kept cannot be read.
    Unreadable {
        /// Where it is.
        path: String,
        /// What is wrong with it.
        error: SidecarError,
    },
    /// These keys were moved since the changes were made: each is a conflict
    /// to show, and nothing was written.
    Stale(Vec<Key>),
}

impl<E: fmt::Display> fmt::Display for LedgerError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Port(error) => write!(f, "the record of the states cannot be reached: {error}"),
            Self::Outside { path, error } => write!(
                f,
                "{}: the record of its states has no place in the project: {error}",
                Shown(path)
            ),
            Self::Unreadable { path, error } => write!(f, "{}: {error}", Shown(path)),
            Self::Stale(keys) => {
                let keys: Vec<String> = keys
                    .iter()
                    .map(|key| format!("`{}`", Shown(key.as_str())))
                    .collect();
                write!(
                    f,
                    "{} moved since; nothing was written, so look at where they stand now",
                    keys.join(", ")
                )
            }
        }
    }
}

impl<E: fmt::Debug + fmt::Display> std::error::Error for LedgerError<E> {}

/// The ledger of `files` mode: a state sidecar for each sheet, in a
/// directory of the project.
///
/// Its files are reached through Lunarlight's port, rooted at the project: a
/// checkout, or a branch read and written through a forge's API. No path
/// climbs out of it, and a write is whole or not at all.
///
/// A write reads the sidecar again and writes only the lines that changed. A
/// sidecar left with no record is removed. One process writes a checkout at
/// a time, so what it read is what it writes over.
#[derive(Debug, Clone)]
pub struct Sidecars<F> {
    dir: String,
    files: F,
}

impl<F> Sidecars<F> {
    /// The sidecars in `dir`, read and written through `files`.
    pub fn new(dir: impl Into<String>, files: F) -> Self {
        Self {
            dir: dir.into(),
            files,
        }
    }

    /// The files they are read and written through.
    pub const fn files(&self) -> &F {
        &self.files
    }
}

/// A file as it was read, and as changes to it make it: a sidecar, or a catalog
/// that is written as one with its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewritten {
    /// Its path, from the project's root.
    pub path: Below,
    /// What it held: nothing where it was not there.
    pub before: Option<String>,
    /// What it is to hold: nothing at all where it is empty, as a sidecar
    /// without a record is, and then the file is to be removed.
    pub after: String,
}

impl<F: Reads> Sidecars<F> {
    /// The sidecar of `sheet` with `changes` made, and nothing written: for a
    /// caller that writes it as one with other files, or only where it still
    /// is what was read. Nothing where the changes change nothing.
    ///
    /// # Errors
    ///
    /// As [`Ledger::write`] is refused.
    pub async fn rewritten(
        &self,
        sheet: &Sheet,
        changes: &[Change],
    ) -> Result<Option<Rewritten>, LedgerError<FilesError>> {
        rerecorded(&self.dir, &self.files, sheet, changes).await
    }
}

/// What the sidecar of `sheet` in `dir` keeps, read through `files`: nothing
/// where there is none.
///
/// # Errors
///
/// As [`Ledger::read`] is refused.
pub async fn recorded<R: Reads>(
    dir: &str,
    files: &R,
    sheet: &Sheet,
) -> Result<Kept, LedgerError<FilesError>> {
    let (path, text) = text(dir, files, sheet).await?;
    let text = text.unwrap_or_default();
    let sidecar = Sidecar::parse(&text).map_err(|error| unreadable(&path, error))?;
    Ok(sidecar.kept())
}

/// The sidecar of `sheet` in `dir` with `changes` made, read through `files`
/// and not written, as [`Sidecars::rewritten`] says.
///
/// # Errors
///
/// As [`Ledger::write`] is refused.
pub async fn rerecorded<R: Reads>(
    dir: &str,
    files: &R,
    sheet: &Sheet,
    changes: &[Change],
) -> Result<Option<Rewritten>, LedgerError<FilesError>> {
    let (path, before) = text(dir, files, sheet).await?;
    let text = before.as_deref().unwrap_or_default();
    let after = {
        let sidecar = Sidecar::parse(text).map_err(|error| unreadable(&path, error))?;
        let stale = sidecar.kept().stale(changes);
        if !stale.is_empty() {
            return Err(LedgerError::Stale(stale));
        }
        sidecar.write(changes)
    };
    Ok((after != text).then_some(Rewritten {
        path,
        before,
        after,
    }))
}

/// The path of `sheet`'s sidecar in `dir`, and its text, where there is one.
async fn text<R: Reads>(
    dir: &str,
    files: &R,
    sheet: &Sheet,
) -> Result<(Below, Option<String>), LedgerError<FilesError>> {
    let path = sheet.sidecar(dir).map_err(|error| LedgerError::Outside {
        path: sheet.path.clone(),
        error,
    })?;
    let bytes = files.bytes(&path, MOST).await;
    let bytes = bytes.map_err(LedgerError::Port)?;
    match bytes.map(String::from_utf8).transpose() {
        Ok(text) => Ok((path, text)),
        Err(error) => Err(unreadable(&path, SidecarError::not_text(&error))),
    }
}

/// That the sidecar at `path` cannot be read.
fn unreadable(path: &Below, error: SidecarError) -> LedgerError<FilesError> {
    LedgerError::Unreadable {
        path: path.as_str().to_owned(),
        error,
    }
}

impl<F: Files> Ledger for Sidecars<F> {
    type Error = FilesError;

    async fn read(&self, sheet: &Sheet) -> Result<Kept, LedgerError<FilesError>> {
        recorded(&self.dir, &self.files, sheet).await
    }

    async fn write(
        &self,
        sheet: &Sheet,
        changes: &[Change],
    ) -> Result<(), LedgerError<FilesError>> {
        let Some(Rewritten { path, after, .. }) = self.rewritten(sheet, changes).await? else {
            return Ok(());
        };
        let done = if after.is_empty() {
            self.files.remove(&path).await.map(drop)
        } else {
            let contents = after.into_bytes();
            self.files.write(&path, contents, Written::SHARED).await
        };
        done.map_err(LedgerError::Port)
    }
}
