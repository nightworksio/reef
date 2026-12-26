//! Where a project's records are in a store.

use reef_model::Key;
use reef_workflow::Sheet;

/// What a record is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Where each translation of a sheet stands: [`StoreLedger`](crate::StoreLedger).
    Ledger,
    /// A sheet's messages, in `store` truth: [`Sheets`](crate::Sheets).
    Sheet,
    /// A sheet's messages as the files and the store last agreed on them, in
    /// `hybrid` truth: the base of the three-way merge ([`merge`](crate::merge)).
    Base,
    /// A key in conflict: [`Queue`](crate::Queue).
    Conflict,
    /// What was said of a message: [`Notes`](crate::Notes).
    Comment,
    /// What was done to a message: [`Notes`](crate::Notes).
    History,
    /// An invite to the editor, which `reef-auth` keeps.
    Invite,
}

impl Kind {
    /// The part of a key that says it.
    const fn part(self) -> &'static str {
        match self {
            Self::Ledger => "ledger",
            Self::Sheet => "sheet",
            Self::Base => "base",
            Self::Conflict => "conflict",
            Self::Comment => "comment",
            Self::History => "history",
            Self::Invite => "invite",
        }
    }
}

/// Where one project's records are: under `reef` and the project's name, so
/// that one store serves several projects.
///
/// A sheet's record is at its kind, its locale and its catalog's path, and a
/// conflict at its sheet's and its key. Each is one part of the key, whatever
/// it holds: a store joins them as it must.
///
/// ```
/// use reef_store::{Kind, Space};
/// use reef_workflow::Sheet;
///
/// let sheet = Sheet { path: "lang/nl/auth.php".into(), locale: "nl".parse()? };
/// let key = Space::new("app").sheet(Kind::Ledger, &sheet);
/// assert_eq!(key, ["reef", "app", "ledger", "nl", "lang/nl/auth.php"]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Space {
    project: String,
}

impl Space {
    /// The records of the project named `project`.
    #[must_use]
    pub fn new(project: impl Into<String>) -> Self {
        Self {
            project: project.into(),
        }
    }

    /// The project's name.
    #[must_use]
    pub fn project(&self) -> &str {
        &self.project
    }

    /// The key every record of `kind` is under.
    #[must_use]
    pub fn all(&self, kind: Kind) -> Vec<String> {
        vec![
            "reef".to_owned(),
            self.project.clone(),
            kind.part().to_owned(),
        ]
    }

    /// The key of `sheet`'s record of `kind`, and of a conflict, the key
    /// each of the sheet's conflicts is under.
    #[must_use]
    pub fn sheet(&self, kind: Kind, sheet: &Sheet) -> Vec<String> {
        let mut key = self.all(kind);
        key.push(sheet.locale.to_string());
        key.push(sheet.path.clone());
        key
    }

    /// The key of the conflict of `key` in `sheet`.
    #[must_use]
    pub fn conflict(&self, sheet: &Sheet, key: &Key) -> Vec<String> {
        self.message(Kind::Conflict, sheet, key)
    }

    /// The key of the record of `kind` of the message `key` in `sheet`: a
    /// conflict, its comments or its history.
    #[must_use]
    pub fn message(&self, kind: Kind, sheet: &Sheet, key: &Key) -> Vec<String> {
        let mut at = self.sheet(kind, sheet);
        at.push(key.as_str().to_owned());
        at
    }
}
