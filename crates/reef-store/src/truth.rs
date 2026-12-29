//! What each truth mode reads and writes.

use std::fmt;

use lunarlight_files::{Files, FilesError};
use lunarlight_store::{Kv, RecordError};
use reef_config::Truth;
use reef_workflow::{Change, Kept, Ledger, LedgerError, Sheet, Sidecars};

use crate::StoreLedger;

/// Where the truth about a translation is.
///
/// - **`files`**: the catalog files in git are the truth, and where each
///   translation stands is in their state sidecars ([`Sidecars`]). A store,
///   where the layer has one, holds drafts, reviews and the conflict queue,
///   and what is accepted becomes a commit or a pull request ([`publish`]).
/// - **`store`**: the store is the truth: the messages are its
///   [`Sheets`](crate::Sheets) and where each stands its [`StoreLedger`].
///   The files are exported from it ([`export`]) and published.
/// - **`hybrid`**: both are written, the files by whoever works on the code
///   and the store by the editor, each as it is written where it alone is the
///   truth, and a sync brings them together ([`Hybrid`](crate::Hybrid)).
///
/// Which of them a layer serves is [`check`](crate::check())'s to say.
///
/// [`publish`]: crate::publish()
/// [`export`]: crate::export()
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The files are the truth.
    Files,
    /// The store is the truth.
    Store,
    /// Both are, kept in step.
    Hybrid,
}

impl Mode {
    /// The mode `truth` asks for.
    #[must_use]
    pub const fn of(truth: Truth) -> Self {
        match truth {
            Truth::Files => Self::Files,
            Truth::Store => Self::Store,
            Truth::Hybrid => Self::Hybrid,
        }
    }
}

/// The ledger of a project's truth mode: its sidecars in `files` truth, the
/// store in `store` truth. In `hybrid` truth each side has its own, which a
/// sync keeps in step.
#[derive(Debug, Clone)]
pub enum Truthful<F, K> {
    /// The state sidecars, in `files` truth.
    Files(Sidecars<F>),
    /// The store, in `store` truth.
    Store(StoreLedger<K>),
}

/// Why the files or the store of a ledger could not be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreached {
    /// The files.
    Files(FilesError),
    /// The store.
    Store(RecordError),
}

impl fmt::Display for Unreached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Files(error) => error.fmt(f),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Unreached {}

/// `error`, with what could not be reached made into `into`'s.
fn reached<E>(error: LedgerError<E>, into: impl FnOnce(E) -> Unreached) -> LedgerError<Unreached> {
    match error {
        LedgerError::Port(error) => LedgerError::Port(into(error)),
        LedgerError::Outside { path, error } => LedgerError::Outside { path, error },
        LedgerError::Unreadable { path, error } => LedgerError::Unreadable { path, error },
        LedgerError::Stale(keys) => LedgerError::Stale(keys),
    }
}

impl<F: Files, K: Kv> Ledger for Truthful<F, K> {
    type Error = Unreached;

    async fn read(&self, sheet: &Sheet) -> Result<Kept, LedgerError<Unreached>> {
        match self {
            Self::Files(sidecars) => sidecars
                .read(sheet)
                .await
                .map_err(|error| reached(error, Unreached::Files)),
            Self::Store(store) => store
                .read(sheet)
                .await
                .map_err(|error| reached(error, Unreached::Store)),
        }
    }

    async fn write(&self, sheet: &Sheet, changes: &[Change]) -> Result<(), LedgerError<Unreached>> {
        match self {
            Self::Files(sidecars) => sidecars
                .write(sheet, changes)
                .await
                .map_err(|error| reached(error, Unreached::Files)),
            Self::Store(store) => store
                .write(sheet, changes)
                .await
                .map_err(|error| reached(error, Unreached::Store)),
        }
    }
}
