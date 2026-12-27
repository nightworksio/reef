//! What the server and the sign-in are asked, and what they answer.
//!
//! The types are those of `reef-server` and `reef-auth` as their answers are
//! written, read here with what the editor shows of them. A field the editor
//! does not read is left out, and passed over.

use std::collections::BTreeMap;

use lunarlight_http::Kept;
use lunarlight_http::percent::encode;
use lunarlight_secret::Secret;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The project, as `GET /api/project` answers it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Project {
    /// The source language.
    pub source: String,
    /// The way it is written: `ltr` or `rtl`.
    pub direction: String,
    /// Each language it is translated into.
    pub locales: Vec<Language>,
}

/// A language the project is translated into.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Language {
    /// Its tag.
    pub locale: String,
    /// The way it is written: `ltr` or `rtl`.
    pub direction: String,
    /// The states of its workflow, in their order.
    pub states: Vec<String>,
}

impl Project {
    /// The language `tag` names.
    #[must_use]
    pub fn language(&self, tag: &str) -> Option<&Language> {
        self.locales.iter().find(|language| language.locale == tag)
    }
}

/// The messages of a language, as `GET /api/queue` answers them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Queue {
    /// Each message, by catalog and key.
    pub messages: Vec<Listed>,
    /// The records that do not read, whose messages are left out.
    pub unkept: Vec<Noted>,
    /// The keys two branches moved apart.
    pub conflicts: Vec<Noted>,
}

/// A message of the queue.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
pub struct Listed {
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The first of its source's texts.
    pub source: String,
    /// The first of its translation's, where one says anything.
    pub translation: Option<String>,
    /// Where it stands.
    pub state: String,
}

/// What is said of a file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Noted {
    /// The file.
    pub path: String,
    /// What.
    pub what: String,
}

/// A text, by its condition: empty for one that always applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    /// When it is shown.
    pub when: String,
    /// The text.
    pub text: String,
}

/// A message, as `GET /api/message` answers it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Message {
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// Its source, each text by its condition.
    pub source: Vec<Text>,
    /// Its translation, where it has one.
    pub translation: Option<Vec<Text>>,
    /// The conditions a translation needs a text for.
    pub asked: Vec<String>,
    /// Where it stands.
    pub state: String,
    /// The states whoever asks may move it to.
    pub moves: Vec<String>,
    /// Whether whoever asks may write its translation.
    pub writable: bool,
    /// What it is now, for an edit to name as what it saw.
    pub version: String,
    /// What the checks say of its translation.
    pub problems: Vec<Found>,
}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Found {
    /// How serious it is: `error` blocks, `warn` does not.
    pub severity: String,
    /// The text it is in, by its condition.
    pub when: String,
    /// What is wrong.
    pub what: String,
}

impl Found {
    /// Whether it keeps the translation from being saved.
    #[must_use]
    pub fn blocks(&self) -> bool {
        self.severity == "error"
    }
}

/// What the checks say of a translation nobody saved yet.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Checked {
    /// What they found.
    pub problems: Vec<Found>,
}

/// What came of a save or a move.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "outcome", rename_all = "lowercase")]
pub enum Outcome {
    /// It is written.
    Written {
        /// Where it stands now.
        state: String,
        /// What the checks warned of.
        warnings: Vec<Found>,
    },
    /// It failed the checks, and nothing is written.
    Failed {
        /// What they found.
        problems: Vec<Found>,
    },
    /// It was not made.
    Refused {
        /// Why, in a word.
        why: String,
        /// What stands in its way.
        what: String,
        /// What to do.
        todo: String,
    },
}

impl Outcome {
    /// Whether the message changed since it was read, so that it is read
    /// again before anything of it is written.
    #[must_use]
    pub fn stale(&self) -> bool {
        matches!(self, Self::Refused { why, .. } if why == "stale")
    }
}

/// The ways to sign in, as `GET /auth/ways` answers them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ways {
    /// Each by its name in `reef.toml`.
    pub ways: Vec<String>,
}

impl Ways {
    /// Whether a link is mailed to whoever asks for one.
    #[must_use]
    pub fn mailed(&self) -> bool {
        self.ways.iter().any(|way| way == "magic-link")
    }

    /// Whether an invite signs somebody in.
    #[must_use]
    pub fn invited(&self) -> bool {
        self.ways.iter().any(|way| way == "invite")
    }
}

/// Somebody, and the roles they hold: whoever is signed in, or whom a link
/// signs in. An invite says who it is for by a `name`, and anything else by
/// an `id`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Somebody {
    /// Who they are.
    #[serde(alias = "name")]
    pub id: String,
    /// The roles they hold in every language.
    pub roles: Vec<String>,
    /// The roles they hold in one language besides.
    pub locales: BTreeMap<String, Vec<String>>,
    /// Until when an invite lets them in, where one does.
    #[serde(default)]
    pub until: Option<String>,
}

/// Who uses the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// Whoever uses this machine: `reef edit` signs nobody in, and has no
    /// route of the sign-in.
    Here,
    /// Somebody who signed in.
    Signed(Somebody),
}

impl Who {
    /// The id what they typed is kept under: the server's own of whoever
    /// uses this machine, which nobody who signs in is given.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Here => "local",
            Self::Signed(somebody) => &somebody.id,
        }
    }
}

/// Which of the links a person followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// One mailed to them, which opens `/sign-in`.
    Mailed,
    /// An invite, which opens `/invite`.
    Invite,
}

/// Which message, by its language, its catalog and its key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The language.
    pub locale: String,
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
}

/// A request to the server. It shows where it goes and never what it
/// carries, as a sign-in's token is in its body.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    /// The method.
    pub method: &'static str,
    /// The path, with its query.
    pub path: String,
    /// The body, as JSON.
    pub body: Option<String>,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.method, self.path)
    }
}

/// `text` as a value in a query.
pub(crate) fn escaped(text: &str) -> String {
    encode(text.as_bytes(), Kept::UNRESERVED)
}

impl Request {
    fn get(path: &str) -> Self {
        Self {
            method: "GET",
            path: path.to_owned(),
            body: None,
        }
    }

    fn sent(method: &'static str, path: &str, body: &serde_json::Value) -> Self {
        Self {
            method,
            path: path.to_owned(),
            body: Some(body.to_string()),
        }
    }

    /// The project.
    #[must_use]
    pub fn project() -> Self {
        Self::get("/api/project")
    }

    /// The messages of `locale`.
    #[must_use]
    pub fn queue(locale: &str) -> Self {
        Self::get(&format!("/api/queue?locale={}", escaped(locale)))
    }

    /// The message at `place`.
    #[must_use]
    pub fn message(place: &Place) -> Self {
        Self::get(&format!(
            "/api/message?locale={}&path={}&key={}",
            escaped(&place.locale),
            escaped(&place.path),
            escaped(&place.key)
        ))
    }

    /// `texts` checked as the translation of the message at `place`.
    #[must_use]
    pub fn check(place: &Place, texts: &[Text]) -> Self {
        let body = json!({
            "locale": place.locale, "path": place.path, "key": place.key, "texts": texts,
        });
        Self::sent("POST", "/api/message/check", &body)
    }

    /// `texts` saved as the translation of the message at `place`, which was
    /// seen at the version `seen`.
    #[must_use]
    pub fn save(place: &Place, seen: &str, texts: &[Text]) -> Self {
        let body = json!({
            "locale": place.locale, "path": place.path, "key": place.key, "seen": seen,
            "texts": texts,
        });
        Self::sent("PUT", "/api/message", &body)
    }

    /// The translation of the message at `place`, which was seen at the
    /// version `seen`, moved to `to`.
    #[must_use]
    pub fn moved(place: &Place, seen: &str, to: &str) -> Self {
        let body = json!({
            "locale": place.locale, "path": place.path, "key": place.key, "seen": seen, "to": to,
        });
        Self::sent("POST", "/api/message/move", &body)
    }

    /// Who is signed in.
    #[must_use]
    pub fn who() -> Self {
        Self::get("/auth/me")
    }

    /// The ways to sign in.
    #[must_use]
    pub fn ways() -> Self {
        Self::get("/auth/ways")
    }

    /// A link mailed to `email`.
    #[must_use]
    pub fn mailed(email: &str) -> Self {
        Self::sent("POST", "/auth/link", &json!({ "email": email }))
    }

    /// Whom `link` signs in with `token`, with nothing spent.
    #[must_use]
    pub fn whom(link: Link, token: &Secret<String>) -> Self {
        let path = match link {
            Link::Mailed => "/auth/link/check",
            Link::Invite => "/auth/invite/check",
        };
        Self::sent("POST", path, &json!({ "token": token.expose() }))
    }

    /// A session begun by `link` with `token`: what the button of its page
    /// sends, and nothing else does.
    #[must_use]
    pub fn open(link: Link, token: &Secret<String>) -> Self {
        let path = match link {
            Link::Mailed => "/auth/link/open",
            Link::Invite => "/auth/invite/open",
        };
        Self::sent("POST", path, &json!({ "token": token.expose() }))
    }

    /// The session ended.
    #[must_use]
    pub fn out() -> Self {
        Self::sent("POST", "/auth/out", &json!({}))
    }
}

/// An answer, as it came: its status and its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The status.
    pub status: u16,
    /// The body.
    pub body: String,
}

/// What a problem document says to a person.
#[derive(Deserialize)]
struct Document {
    detail: String,
    #[serde(default)]
    todo: String,
    /// The code of a problem of Reef's own.
    #[serde(default)]
    code: String,
    /// The kind of a refusal of Lunarlight's.
    #[serde(default)]
    kind: String,
}

/// The codes and the kinds that say nobody is signed in: that the API knows
/// nobody, that the sign-in knows nobody, and that there is no session, or it
/// was left unused or is too old. A 401 that says none of them is another's,
/// as a proxy's, and signing in again mends none of it.
const SIGNED_OUT: [&str; 5] = [
    "REEF-SERVER-1",
    "REEF-AUTH-1",
    "no_session",
    "session_idle",
    "session_expired",
];

/// Why something asked for did not come: in words, with what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    /// The status it was answered with, or none where nothing answered.
    pub status: Option<u16>,
    /// What is wrong.
    pub what: String,
    /// What to do.
    pub todo: String,
    /// Whether it is that nobody is signed in.
    pub signed_out: bool,
}

impl Trouble {
    /// That nothing answered at all.
    #[must_use]
    pub fn unanswered() -> Self {
        Self {
            status: None,
            what: "Reef does not answer.".to_owned(),
            todo: "See that it is running and that you are online, and try again.".to_owned(),
            signed_out: false,
        }
    }
}

impl Answer {
    /// Whether it is what was asked for.
    const fn came(&self) -> bool {
        self.status >= 200 && self.status < 300
    }

    /// Why it is not: what its problem document says, or that it is none the
    /// editor can read.
    fn trouble(&self) -> Trouble {
        let said = serde_json::from_str::<Document>(&self.body).ok();
        let nobody = |said: &Document| {
            let named = [said.code.as_str(), said.kind.as_str()];
            named.iter().any(|name| SIGNED_OUT.contains(name))
        };
        let signed_out = self.status == 401 && said.as_ref().is_some_and(nobody);
        let (what, todo) = said.map_or_else(
            || {
                (
                    format!("Reef answered with something unexpected ({}).", self.status),
                    "Read the page again. Where it goes on, tell whoever runs Reef.".to_owned(),
                )
            },
            |said| (said.detail, said.todo),
        );
        Trouble {
            status: Some(self.status),
            what,
            todo,
            signed_out,
        }
    }

    /// What was asked for.
    ///
    /// # Errors
    ///
    /// Why it did not come.
    pub fn read<T: DeserializeOwned>(&self) -> Result<T, Trouble> {
        let read = serde_json::from_str(&self.body).ok();
        read.filter(|_| self.came()).ok_or_else(|| self.trouble())
    }

    /// That what was asked for is done, whatever the body says.
    ///
    /// # Errors
    ///
    /// Why it is not.
    pub fn done(&self) -> Result<(), Trouble> {
        if self.came() {
            Ok(())
        } else {
            Err(self.trouble())
        }
    }

    /// What came of a save or a move, which is the answer whatever its
    /// status.
    ///
    /// # Errors
    ///
    /// Why nothing came of it: a problem document.
    pub fn edited(&self) -> Result<Outcome, Trouble> {
        serde_json::from_str(&self.body).map_err(|_| self.trouble())
    }

    /// Who uses the editor, as [`Request::who`] was answered: a server that
    /// has no such route signs nobody in.
    ///
    /// # Errors
    ///
    /// That nobody is signed in, or why it is not known.
    pub fn who(&self) -> Result<Who, Trouble> {
        if self.status == 404 {
            return Ok(Who::Here);
        }
        self.read().map(Who::Signed)
    }
}

#[cfg(test)]
mod tests;
