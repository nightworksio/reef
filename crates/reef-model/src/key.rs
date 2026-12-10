//! The names things go by: a message's key, a translation's state and a
//! person's role.

use std::fmt;

use serde::Deserialize;

/// A message's id, written as code asks for it: `auth.failed` in Laravel,
/// `common:save` in i18next.
///
/// A namespace that comes from the file's name is part of the key, so the key
/// of a catalog and the key of a call in code compare equal. gettext's
/// `msgctxt` is part of it too, before a `\u{4}`, as in a compiled catalog.
///
/// A key is unique in its catalog, not in the project: a Laravel app and its
/// Vue pages can both have an `auth.failed`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key(String);

impl Key {
    /// The key written `text`.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The key, as code writes it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

/// Where a translation stands in the workflow.
///
/// A project names its own states. Two are in every workflow, because Reef
/// itself moves translations into them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
pub struct State(String);

impl State {
    /// The state of a message that has no translation.
    pub const MISSING: &str = "missing";
    /// The state of a translation whose source has changed since.
    pub const OUTDATED: &str = "outdated";

    /// The state named `id`.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The state's id.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

/// What someone may do in the locales they were given.
///
/// A project names its own roles beside the three every project has. A role
/// may include others, and then whoever holds it may do what they allow too.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
pub struct Role(String);

impl Role {
    /// Translates.
    pub const TRANSLATOR: &str = "translator";
    /// Reviews what others translated, and may translate.
    pub const REVIEWER: &str = "reviewer";
    /// Runs the project, and may review.
    pub const ADMIN: &str = "admin";

    /// The role named `id`.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The role's id.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_a_state_and_a_role_are_the_text_they_were_made_of() {
        let key = Key::new("auth.failed");
        assert_eq!(
            (key.as_str(), key.to_string().as_str()),
            ("auth.failed", "auth.failed")
        );
        let state = State::new(State::MISSING);
        assert_eq!(
            (state.as_str(), state.to_string().as_str()),
            ("missing", "missing")
        );
        let role = Role::new(Role::REVIEWER);
        assert_eq!(
            (role.as_str(), role.to_string().as_str()),
            ("reviewer", "reviewer")
        );
    }
}
