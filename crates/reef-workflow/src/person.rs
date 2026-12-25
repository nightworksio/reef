//! Who asks, and the roles they hold in each locale.
//!
//! The server reads the person who sent a request from what an admission put
//! beside it, and the sign-in of `reef-auth` is one such admission; so the
//! person is here, below them both.

use std::collections::BTreeMap;

use reef_model::{Locale, Role};

use crate::Actor;

/// A person, by the id the editor's sign-in knows them by, and the roles
/// they hold in each locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// Who they are: what a state sidecar records them as, after `person:`.
    pub id: String,
    /// The roles they hold.
    pub roles: Roles,
}

/// The roles one person holds: some in every locale, and some in a locale
/// alone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roles {
    /// The roles held in every locale.
    pub everywhere: Vec<Role>,
    /// The roles held in one locale besides, by its tag.
    pub locales: BTreeMap<Locale, Vec<Role>>,
}

impl Roles {
    /// The roles held in `locale`: those held everywhere, then those of the
    /// locale, each once. A locale is the same however its tag is cased.
    #[must_use]
    pub fn of(&self, locale: &Locale) -> Vec<Role> {
        let canonical = locale.canonical();
        let own = self
            .locales
            .iter()
            .filter(|(tag, _)| tag.canonical() == canonical)
            .flat_map(|(_, roles)| roles);
        let mut held: Vec<Role> = Vec::new();
        for role in self.everywhere.iter().chain(own) {
            if !held.contains(role) {
                held.push(role.clone());
            }
        }
        held
    }
}

impl Person {
    /// The id of the one person of `reef edit`, on this machine.
    pub const LOCAL: &'static str = "local";

    /// The one person of `reef edit`, which signs nobody in: whoever uses
    /// this machine, an admin of every locale.
    #[must_use]
    pub fn local() -> Self {
        Self {
            id: Self::LOCAL.to_owned(),
            roles: Roles {
                everywhere: vec![Role::new(Role::ADMIN)],
                locales: BTreeMap::new(),
            },
        }
    }

    /// Who moves a translation of `locale` when they do: them, with the
    /// roles they hold there.
    #[must_use]
    pub fn actor(&self, locale: &Locale) -> Actor {
        Actor::Person {
            id: self.id.clone(),
            roles: self.roles.of(locale),
        }
    }
}

#[cfg(test)]
mod tests;
