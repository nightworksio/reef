//! Where the record of each translation's standing is kept: the port, and
//! the state sidecars that serve it in `files` mode.

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;

use reef_model::{Catalog, Key, Locale};

use crate::Standing;
use crate::sidecar::{Sidecar, SidecarError};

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
    /// ```
    /// use reef_workflow::Sheet;
    ///
    /// let sheet = Sheet { path: "lang/nl/auth.php".into(), locale: "nl".parse()? };
    /// assert_eq!(sheet.sidecar(".reef/state"), ".reef/state/nl/lang/nl/auth.php.jsonl");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn sidecar(&self, dir: &str) -> String {
        format!(
            "{}/{}/{}.jsonl",
            dir.trim_end_matches('/'),
            self.locale,
            self.path
        )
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
    /// The keys of `changes` that do not know what is kept: a change names
    /// what it saw as `was`, and that is not what is there now. A key kept
    /// twice is known to whoever saw either record.
    ///
    /// Changes are taken in turn, so a second change of a key knows what the
    /// first made of it.
    #[must_use]
    pub fn stale(&self, changes: &[Change]) -> Vec<Key> {
        let mut now: BTreeMap<&Key, Option<&Standing>> = BTreeMap::new();
        let mut stale = Vec::new();
        for change in changes {
            let known = match now.get(&change.key) {
                Some(made) => change.was.as_ref() == *made,
                None => match self.twice.get(&change.key) {
                    Some(twice) => change.was.as_ref().is_some_and(|was| twice.contains(was)),
                    None => change.was.as_ref() == self.standings.get(&change.key),
                },
            };
            if !known && !stale.contains(&change.key) {
                stale.push(change.key.clone());
            }
            now.insert(&change.key, change.now.as_ref());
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
    /// What its writer saw kept for it, none for a key that was not there.
    /// A write is refused when that is no longer so: someone else moved it
    /// in between.
    pub was: Option<Standing>,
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
            Self::Unreadable { path, error } => write!(f, "{path}: {error}"),
            Self::Stale(keys) => {
                let keys: Vec<String> = keys.iter().map(|key| format!("`{key}`")).collect();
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

/// Text files by their path from the project's root: a checkout, or a
/// branch read and written through a forge's API.
pub trait Texts: Sync {
    /// Why a file could not be read or written.
    type Error;

    /// The text of the file at `path`, none where there is no file.
    ///
    /// # Errors
    ///
    /// The file is there and could not be read.
    fn read(&self, path: &str) -> impl Future<Output = Result<Option<String>, Self::Error>> + Send;

    /// Writes `text` to the file at `path`, with the directories it needs,
    /// or removes the file for none.
    ///
    /// # Errors
    ///
    /// The file could not be written or removed.
    fn write(
        &self,
        path: &str,
        text: Option<&str>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

/// The ledger of `files` mode: a state sidecar for each sheet, in a
/// directory of the project.
///
/// A write reads the sidecar again and writes only the lines that changed. A
/// sidecar left with no record is removed. One process writes a checkout at
/// a time, so what it read is what it writes over.
#[derive(Debug, Clone)]
pub struct Sidecars<T> {
    dir: String,
    texts: T,
}

impl<T> Sidecars<T> {
    /// The sidecars in `dir`, read and written through `texts`.
    pub fn new(dir: impl Into<String>, texts: T) -> Self {
        Self {
            dir: dir.into(),
            texts,
        }
    }

    /// The files they are read and written through.
    pub const fn texts(&self) -> &T {
        &self.texts
    }
}

impl<T: Texts> Sidecars<T> {
    /// The path of `sheet`'s sidecar, and its text: empty where there is
    /// none.
    async fn text(&self, sheet: &Sheet) -> Result<(String, String), LedgerError<T::Error>> {
        let path = sheet.sidecar(&self.dir);
        let text = self.texts.read(&path).await.map_err(LedgerError::Port)?;
        Ok((path, text.unwrap_or_default()))
    }
}

/// The sidecar `text` at `path`.
fn parsed<'t, E>(path: &str, text: &'t str) -> Result<Sidecar<'t>, LedgerError<E>> {
    Sidecar::parse(text).map_err(|error| LedgerError::Unreadable {
        path: path.to_owned(),
        error,
    })
}

impl<T: Texts> Ledger for Sidecars<T>
where
    T::Error: Send,
{
    type Error = T::Error;

    async fn read(&self, sheet: &Sheet) -> Result<Kept, LedgerError<T::Error>> {
        let (path, text) = self.text(sheet).await?;
        Ok(parsed(&path, &text)?.kept())
    }

    async fn write(&self, sheet: &Sheet, changes: &[Change]) -> Result<(), LedgerError<T::Error>> {
        let (path, text) = self.text(sheet).await?;
        let written = {
            let sidecar = parsed(&path, &text)?;
            let stale = sidecar.kept().stale(changes);
            if !stale.is_empty() {
                return Err(LedgerError::Stale(stale));
            }
            sidecar.write(changes)
        };
        if written == text {
            return Ok(());
        }
        let written = (!written.is_empty()).then_some(written.as_str());
        self.texts
            .write(&path, written)
            .await
            .map_err(LedgerError::Port)
    }
}
