//! What came of a sync, and what kept one from being made.

use std::fmt;

use lunarlight_files::FilesError;
use lunarlight_store::RecordError;
use reef_model::Key;
use reef_workflow::{LedgerError, Sheet};

use crate::queue::Mismatch;
use crate::{Conflict, SheetError};

/// What came of a sync, or would.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Synced {
    /// Each sheet that was read, in the order they were taken.
    pub sheets: Vec<SyncedSheet>,
    /// Each sheet that was not synced, or not to its end, with why. What was
    /// written of it stays, and the next sync goes on from there.
    pub failed: Vec<(Sheet, String)>,
}

/// What came of one sheet, or would.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedSheet {
    /// The sheet.
    pub sheet: Sheet,
    /// The messages written into its file, or its sidecar.
    pub to_file: Vec<Key>,
    /// The messages written into the store, or its record.
    pub to_store: Vec<Key>,
    /// What only someone can decide: in the queue, with both sides as they
    /// were.
    pub conflicts: Vec<Conflict>,
    /// The messages the file cannot take as the store has them, each with
    /// why. Both sides are as they were.
    pub unwritten: Vec<(Key, String)>,
}

impl SyncedSheet {
    /// A sheet nothing came of.
    pub(crate) fn of(sheet: &Sheet) -> Self {
        Self {
            sheet: sheet.clone(),
            to_file: Vec::new(),
            to_store: Vec::new(),
            conflicts: Vec::new(),
            unwritten: Vec::new(),
        }
    }

    /// Whether both sides held the same already.
    #[must_use]
    pub const fn is_unchanged(&self) -> bool {
        self.to_file.is_empty() && self.to_store.is_empty() && self.is_settled()
    }

    /// Whether both sides hold the same now.
    #[must_use]
    pub const fn is_settled(&self) -> bool {
        self.conflicts.is_empty() && self.unwritten.is_empty()
    }
}

impl Synced {
    pub(crate) fn fail(&mut self, sheet: &Sheet, why: &str) {
        self.failed.push((sheet.clone(), why.to_owned()));
    }

    /// Whether the files and the store hold the same now, all of it.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.failed.is_empty() && self.sheets.iter().all(SyncedSheet::is_settled)
    }
}

/// Why a sheet was not synced.
pub(crate) struct Failure {
    pub(crate) why: String,
    /// Whether the store is out of reach, as it is for every sheet then.
    pub(crate) away: bool,
}

impl Failure {
    pub(crate) fn of(why: impl fmt::Display) -> Self {
        let why = why.to_string();
        Self { why, away: false }
    }
}

impl From<FilesError> for Failure {
    fn from(error: FilesError) -> Self {
        Self::of(error)
    }
}

impl From<lunarlight_files::Error> for Failure {
    fn from(error: lunarlight_files::Error) -> Self {
        Self::of(error)
    }
}

impl From<std::string::FromUtf8Error> for Failure {
    fn from(_: std::string::FromUtf8Error) -> Self {
        Self::of("it is not UTF-8 text, which is all Reef writes")
    }
}

impl From<crate::catalogs::Unread> for Failure {
    fn from(error: crate::catalogs::Unread) -> Self {
        Self::of(error)
    }
}

impl From<reef_formats::Error> for Failure {
    fn from(error: reef_formats::Error) -> Self {
        Self::of(format_args!("it cannot be read: {error}"))
    }
}

impl From<LedgerError<FilesError>> for Failure {
    fn from(error: LedgerError<FilesError>) -> Self {
        Self::of(error)
    }
}

impl From<RecordError> for Failure {
    fn from(error: RecordError) -> Self {
        let away = matches!(error, RecordError::Store(_));
        Self {
            away,
            ..Self::of(error)
        }
    }
}

impl From<LedgerError<RecordError>> for Failure {
    fn from(error: LedgerError<RecordError>) -> Self {
        match error {
            LedgerError::Port(error) => error.into(),
            error => Self::of(error),
        }
    }
}

impl From<SheetError> for Failure {
    fn from(error: SheetError) -> Self {
        match error {
            SheetError::Store(error) => error.into(),
            error @ SheetError::Stale(_) => Self::of(error),
        }
    }
}

/// Why a conflict was not settled as someone chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unchosen {
    /// The conflict is of where a translation stands, which is settled by a
    /// move ([`Queued::stand`](crate::Queued::stand)).
    Mismatch,
    /// It moved since it was seen: the next sync finds it as it is now.
    Moved,
    /// The store failed, or holds what is no record of Reef's: why.
    Unwritten(String),
}

impl fmt::Display for Unchosen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mismatch => Mismatch.fmt(f),
            Self::Moved => f.write_str("it moved since it was seen; sync, and look at it again"),
            Self::Unwritten(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Unchosen {}

impl From<RecordError> for Unchosen {
    fn from(error: RecordError) -> Self {
        Self::Unwritten(error.to_string())
    }
}

impl From<SheetError> for Unchosen {
    fn from(error: SheetError) -> Self {
        match error {
            SheetError::Store(error) => error.into(),
            SheetError::Stale(_) => Self::Moved,
        }
    }
}

impl From<LedgerError<RecordError>> for Unchosen {
    fn from(error: LedgerError<RecordError>) -> Self {
        Self::Unwritten(error.to_string())
    }
}
