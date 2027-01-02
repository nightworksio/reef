//! The passkeys of whoever is signed in, as they see, add and remove them, and
//! the sign-in by one.
//!
//! A browser makes a passkey and answers with it: the page hands it what the
//! server asks, and the server what it answers ([`Request::keep_passkey`],
//! [`Request::open_passkey`]), and neither is read on the way. What a browser
//! does not do is said here in words ([`Declined`]).

use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{Request, Trouble, Who};

/// A passkey, as `GET /api/passkeys` answers each.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Passkey {
    /// What it is removed by.
    pub id: String,
    /// What its holder calls it.
    pub name: String,
    /// When it was added, in seconds since 1970.
    pub added: i64,
    /// When it last signed them in, where it did.
    #[serde(default)]
    pub used: Option<i64>,
    /// Whether it is on their other devices too.
    pub synced: bool,
}

/// Why somebody has no page of passkeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Without {
    /// Nobody signs in here, so nobody has a passkey.
    Here,
    /// The project does not offer them.
    Unoffered,
}

impl Without {
    /// Why `who` has none, where they may have none.
    #[must_use]
    pub fn of(who: &Who) -> Option<Self> {
        match who {
            Who::Here => Some(Self::Here),
            Who::Signed(somebody) => (!somebody.passkeys).then_some(Self::Unoffered),
        }
    }
}

/// Why a browser answered with no passkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declined {
    /// Whoever was asked did not go on, or not in time: a browser says no more.
    Stopped,
    /// What was to hold the passkey holds one of theirs already.
    Already,
    /// The browser has none, or not for this address.
    Unable,
}

impl Declined {
    /// What the browser's error `name` comes to.
    #[must_use]
    pub fn named(name: &str) -> Self {
        match name {
            "NotAllowedError" | "AbortError" => Self::Stopped,
            "InvalidStateError" => Self::Already,
            _ => Self::Unable,
        }
    }

    /// It in words, with what to do.
    #[must_use]
    pub fn trouble(self) -> Trouble {
        let (what, todo) = match self {
            Self::Stopped => (
                "No passkey was used: it was stopped, or took too long.",
                "Try again when you have your device at hand.",
            ),
            Self::Already => (
                "This device or password manager has a passkey of yours for this editor already.",
                "Use that one, or choose another device to add one on.",
            ),
            Self::Unable => (
                "This browser cannot use a passkey here.",
                "Use another browser, or sign in another way.",
            ),
        };
        Trouble::said(what.to_owned(), todo.to_owned())
    }
}

/// Why a passkey signed nobody in, of what the server answered. It tells nobody
/// why one is refused, so this says what there is to do about each reason.
#[must_use]
pub fn unopened(trouble: Trouble) -> Trouble {
    let (what, todo) = match trouble.status {
        Some(400) => ("The sign-in took too long.", "Try again."),
        Some(401) => (
            "This passkey signs nobody in here.",
            "Sign in another way. You can then add a passkey on the page \u{201c}Passkeys\u{201d}.",
        ),
        _ => return trouble,
    };
    Trouble::said(what.to_owned(), todo.to_owned())
}

/// Why a passkey was not added, of what the server answered: with what to do
/// where it does not say.
#[must_use]
pub fn unadded(trouble: Trouble) -> Trouble {
    if trouble.todo.is_empty() {
        Trouble {
            todo: "Add it again.".to_owned(),
            ..trouble
        }
    } else {
        trouble
    }
}

impl Request {
    /// The passkeys of whoever asks.
    #[must_use]
    pub fn passkeys() -> Self {
        Self::get("/api/passkeys")
    }

    /// What a browser is asked to make a passkey called `name` with.
    #[must_use]
    pub fn add_passkey(name: &str) -> Self {
        Self::sent("POST", "/api/passkeys", &json!({ "name": name }))
    }

    /// The passkey `name` that the browser made, kept: `made` is its answer.
    #[must_use]
    pub fn keep_passkey(name: &str, made: &Value) -> Self {
        let body = json!({ "name": name, "response": made });
        Self::sent("POST", "/api/passkeys/keep", &body)
    }

    /// The passkey `id`, removed.
    #[must_use]
    pub fn drop_passkey(id: &str) -> Self {
        Self::sent("POST", "/api/passkeys/remove", &json!({ "id": id }))
    }

    /// What a browser is asked to sign in by a passkey with.
    #[must_use]
    pub fn passkey() -> Self {
        Self::sent("POST", "/auth/passkey", &json!({}))
    }

    /// A session of whoever the passkey is of that the browser `answered` with.
    #[must_use]
    pub fn open_passkey(answered: &Value) -> Self {
        Self::sent("POST", "/auth/passkey/open", answered)
    }
}

#[cfg(test)]
mod tests;
