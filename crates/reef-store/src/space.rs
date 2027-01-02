//! Where a project's records are in a store.

use lunarlight_crypto::Digest;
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
    /// What the engines were asked for in a day or a month, which `reef-server`
    /// counts.
    Spent,
    /// A passkey somebody signs in with, which `reef-auth` keeps.
    Passkey,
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
            Self::Spent => "spent",
            Self::Passkey => "passkey",
        }
    }
}

/// The most bytes of a key a store writes under, counted as Lunarlight's stores
/// do: those of its parts, and one for each.
const MOST: usize = 512;

/// The bytes a digest takes in the place of a part, with the one for it.
const DIGESTED: usize = MARK.len() + 64 + 1;

/// What a part begins with that is the digest of a longer one.
const MARK: &str = "sha256:";

/// `part` as it stands after `before`, where the two leave `room` of what a
/// store takes, or else its digest. One that begins as a digest does is always
/// written as one, so that no two parts are ever the same.
fn fitting(before: &[String], part: &str, room: usize) -> String {
    let parts = before.iter().map(String::as_str).chain([part]);
    let size = parts.fold(room, |size, part| {
        size.saturating_add(part.len()).saturating_add(1)
    });
    if size > MOST || part.starts_with(MARK) {
        format!("{MARK}{}", Digest::of(part.as_bytes()).hex())
    } else {
        part.to_owned()
    }
}

/// Where one project's records are: under `reef` and the project's name, so
/// that one store serves several projects.
///
/// A sheet's record is at its kind, its locale and its catalog's path, and a
/// conflict at its sheet's and its key. Each is one part of the key, whatever
/// it holds: a store joins them as it must.
///
/// A path and a message's key are as long as a project makes them, and a store
/// writes under no more than 512 bytes. One that does not fit is there by its
/// digest. Each record says itself what it is of, so nothing is read back out of
/// its key.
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
        // Whatever message is after it, the sheet's own part is the same: it is
        // what the conflicts of a sheet are listed by.
        let path = fitting(&key, &sheet.path, DIGESTED);
        key.push(path);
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
        let key = fitting(&at, key.as_str(), 0);
        at.push(key);
        at
    }
}
