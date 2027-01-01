//! The access keys of whoever is signed in, as they see, make and revoke them
//! for a coding assistant.
//!
//! The server says what a key of theirs may be for ([`Opens`]) and decides
//! whether one is made, so a [`Form`] sends what is filled in, and what is
//! wrong with it is said by the server's words alone.

use std::collections::BTreeSet;

use lunarlight_secret::Secret;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::{Request, Who, secret};

/// What every key is for, whatever else it is.
const READ: &str = "read";

/// What a key may be for, as `GET /auth/me` answers it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Opens {
    /// Where an assistant reaches the tools.
    pub address: String,
    /// What it may do.
    pub uses: Vec<String>,
    /// The days it lasts unless its maker says.
    pub days: u16,
    /// The most days one may.
    pub most: u16,
}

impl Opens {
    /// What there is to choose: every key reads.
    pub fn choices(&self) -> impl Iterator<Item = &String> {
        self.uses.iter().filter(|one| *one != READ)
    }
}

/// An access key, as `GET /api/keys` answers each.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Key {
    /// What it is revoked by.
    pub id: String,
    /// What its maker calls it.
    pub name: String,
    /// What it may do.
    pub uses: Vec<String>,
    /// When it was made, in seconds since 1970, as each time here is.
    pub created: i64,
    /// When its time is up.
    pub expires: i64,
    /// When it was last used, to the hour, where it was.
    #[serde(default)]
    pub used: Option<i64>,
    /// Whether it opens anything now.
    pub stands: bool,
}

/// A key just made, as `POST /api/keys` answers it.
#[derive(Debug, Clone, Deserialize)]
pub struct Made {
    /// The key itself, which is answered this once.
    #[serde(deserialize_with = "secret")]
    pub secret: Secret<String>,
    /// What is listed of it.
    pub key: Key,
}

/// The key somebody asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wanted {
    name: String,
    uses: BTreeSet<String>,
    days: u16,
}

/// A key as somebody fills it in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Form {
    /// What they call it.
    pub name: String,
    /// What it may do beside reading.
    pub uses: BTreeSet<String>,
    /// The days it lasts, as they are typed.
    pub days: String,
}

impl Form {
    /// One nobody filled in yet: a key that reads alone, for the server's
    /// preset of days.
    #[must_use]
    pub fn new(opens: &Opens) -> Self {
        Self {
            days: opens.days.to_string(),
            ..Self::default()
        }
    }

    /// The key it asks for. A time that is no number is sent as none, for the
    /// server to refuse.
    #[must_use]
    pub fn wanted(&self) -> Wanted {
        Wanted {
            name: self.name.clone(),
            uses: self.uses.clone(),
            days: self.days.trim().parse().unwrap_or_default(),
        }
    }
}

/// Why somebody has no page of keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyless {
    /// Nobody signs in here, so nobody has a key.
    Here,
    /// The project serves no assistant over HTTP.
    Unserved,
}

impl Keyless {
    /// What a key of `who` may be for, or why they have none.
    ///
    /// # Errors
    ///
    /// Why they have none.
    pub fn or(who: &Who) -> Result<Opens, Self> {
        match who {
            Who::Here => Err(Self::Here),
            Who::Signed(somebody) => somebody.keys.clone().ok_or(Self::Unserved),
        }
    }
}

impl Request {
    /// The access keys of whoever asks.
    #[must_use]
    pub fn keys() -> Self {
        Self::get("/api/keys")
    }

    /// The access key `wanted`, made.
    #[must_use]
    pub fn key(wanted: &Wanted) -> Self {
        Self::sent("POST", "/api/keys", &json!(wanted))
    }

    /// The access key `id`, revoked.
    #[must_use]
    pub fn drop_key(id: &str) -> Self {
        Self::sent("POST", "/api/keys/revoke", &json!({ "id": id }))
    }
}

#[cfg(test)]
mod tests;
