//! The invites of a project, as an admin sees, makes and revokes them.
//!
//! The server says what somebody may give ([`Gives`]) and decides whether an
//! invite is made. A [`Form`] offers no more than that, and sends whatever is
//! filled in, so that what is wrong with it is said by the server's words
//! alone.

use std::collections::{BTreeMap, BTreeSet};

use lunarlight_secret::Secret;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;

use crate::api::{Request, Ways, Who};

/// What somebody may give by an invite, as `GET /auth/me` answers it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Gives {
    /// The roles in every language.
    pub roles: Vec<String>,
    /// The roles in one language, by its tag.
    pub locales: BTreeMap<String, Vec<String>>,
    /// The days an invite stands unless its maker says.
    pub days: u16,
    /// The most days one may.
    pub most: u16,
}

/// An invite, as `GET /api/invites` answers each.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Invite {
    /// The id of whom it lets in.
    pub id: String,
    /// Who it is for.
    pub name: String,
    /// The roles it gives in every language.
    pub roles: Vec<String>,
    /// The roles it gives in one language besides.
    pub locales: BTreeMap<String, Vec<String>>,
    /// Who made it, by their id.
    pub by: String,
    /// Whether whoever runs the server made it, and nobody by that id.
    pub host: bool,
    /// When it was made.
    pub at: String,
    /// When its time is up.
    pub until: String,
    /// When it was revoked, where it was.
    pub revoked: Option<String>,
    /// Whether it lets its person in now.
    pub stands: bool,
}

/// An invite just made, as `POST /api/invites` answers it.
#[derive(Debug, Clone, Deserialize)]
pub struct Made {
    /// Whom it is for.
    pub invite: Named,
    /// Its link, which is answered this once.
    #[serde(deserialize_with = "secret")]
    pub link: Secret<String>,
}

/// Whom an invite is for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Named {
    /// The id it gives them.
    pub id: String,
    /// What it calls them.
    pub name: String,
}

fn secret<'de, D: Deserializer<'de>>(from: D) -> Result<Secret<String>, D::Error> {
    String::deserialize(from).map(Secret::new)
}

/// The invite somebody asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wanted {
    name: String,
    roles: Vec<String>,
    locales: BTreeMap<String, Vec<String>>,
    days: u16,
}

/// An invite as somebody fills it in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Form {
    /// Who it is for.
    pub name: String,
    /// Whether it opens every language.
    pub everywhere: bool,
    /// The languages it opens, where not every one.
    pub locales: BTreeSet<String>,
    /// The roles it gives.
    pub roles: BTreeSet<String>,
    /// The days it stands, as they are typed.
    pub days: String,
}

impl Form {
    /// One nobody filled in yet: the days are the server's preset, and a
    /// language is chosen where there is one alone to choose.
    #[must_use]
    pub fn new(gives: &Gives) -> Self {
        let one = gives.roles.is_empty() && gives.locales.len() == 1;
        let locales = gives.locales.keys().filter(|_| one).cloned();
        Self {
            locales: locales.collect(),
            days: gives.days.to_string(),
            ..Self::default()
        }
    }

    /// The roles to choose from: those `gives` has in every language it is to
    /// open, and any there are while none is chosen.
    #[must_use]
    pub fn offered(&self, gives: &Gives) -> Vec<String> {
        if self.everywhere {
            return gives.roles.clone();
        }
        let all: BTreeSet<&String> = gives.locales.values().flatten().collect();
        let chosen = gives.locales.iter();
        let chosen: Vec<_> = chosen
            .filter(|(locale, _)| self.locales.contains(*locale))
            .collect();
        let held = |role: &&String| chosen.iter().all(|(_, roles)| roles.contains(role));
        all.into_iter().filter(held).cloned().collect()
    }

    /// The invite it asks for: of the roles chosen, those still offered. A
    /// time that is no number is sent as none, for the server to refuse.
    #[must_use]
    pub fn wanted(&self, gives: &Gives) -> Wanted {
        let offered = self.offered(gives).into_iter();
        let roles: Vec<String> = offered.filter(|role| self.roles.contains(role)).collect();
        let (roles, locales) = if self.everywhere {
            (roles, BTreeMap::new())
        } else {
            let locales = self.locales.iter();
            let locales = locales.map(|locale| (locale.clone(), roles.clone()));
            (Vec::new(), locales.collect())
        };
        Wanted {
            name: self.name.clone(),
            roles,
            locales,
            days: self.days.trim().parse().unwrap_or_default(),
        }
    }
}

/// `chosen` with `one` in it, or not.
pub fn choose(chosen: &mut BTreeSet<String>, one: &str, is: bool) {
    if is {
        chosen.insert(one.to_owned());
    } else {
        chosen.remove(one);
    }
}

/// Why somebody has no page of invites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Barred {
    /// Nobody signs in here, so nobody is invited.
    Here,
    /// The project offers no invites.
    Unoffered,
    /// Inviting is not theirs to do.
    Theirs,
}

impl Barred {
    /// Why `who` may not invite, where the project offers `ways` to sign in.
    #[must_use]
    pub fn of(who: &Who, ways: &Ways) -> Self {
        match who {
            Who::Here => Self::Here,
            Who::Signed(_) if ways.invited() => Self::Theirs,
            Who::Signed(_) => Self::Unoffered,
        }
    }
}

impl Request {
    /// The invites whoever asks may see.
    #[must_use]
    pub fn invites() -> Self {
        Self::get("/api/invites")
    }

    /// The invite `wanted`, made.
    #[must_use]
    pub fn invite(wanted: &Wanted) -> Self {
        Self::sent("POST", "/api/invites", &json!(wanted))
    }

    /// The invite `id`, revoked.
    #[must_use]
    pub fn revoke(id: &str) -> Self {
        Self::sent("POST", "/api/invites/revoke", &json!({ "id": id }))
    }
}

#[cfg(test)]
mod tests;
