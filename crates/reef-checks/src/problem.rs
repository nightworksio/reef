//! What a check finds wrong with a text.

use std::fmt;

use reef_config::{Check, Severity};

/// Something wrong with a translation: a check result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The check of the gate it fails.
    pub check: Check,
    /// How serious it is, as `reef.toml` says for the locale.
    pub severity: Severity,
    /// The text it is in, by its condition, empty for one that always
    /// applies.
    pub when: String,
    /// What is wrong, naming no more than the message and the translation
    /// hold.
    pub what: String,
}

impl Problem {
    /// Whether it keeps the translation from passing the gate.
    #[must_use]
    pub fn blocks(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.when.is_empty() {
            write!(f, "[{}] ", self.when)?;
        }
        write!(f, "{} ({})", self.what, self.check.name())
    }
}
