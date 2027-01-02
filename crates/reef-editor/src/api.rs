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
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;

use crate::access::Opens;
use crate::invites::Gives;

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
    /// What whoever asks may do in it.
    pub may: May,
    /// The states in which an engine's translation may take a translation's
    /// place: none where no engine is asked for the language.
    #[serde(default)]
    pub again: Vec<String>,
}

/// What somebody may do in a language, as the server says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct May {
    /// Whether they may have the engines asked.
    pub translate: bool,
    /// Whether they may settle a conflict and mark a translation outdated.
    pub review: bool,
    /// Whether they may approve one.
    pub approve: bool,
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
    /// What it is as it is listed, for an approval to name as what it saw.
    pub version: String,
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
    #[serde(default)]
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

/// What is shown beside a message, as `GET /api/message/context` answers it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Context {
    /// The glossary's terms in it.
    pub glossary: Vec<Term>,
    /// Earlier translations of texts like it, best first.
    pub memory: Vec<Remembered>,
    /// Where the code uses it.
    pub usages: Vec<Usage>,
    /// Its picture in the running app, where one was taken.
    #[serde(default)]
    pub picture: Option<Picture>,
}

/// The picture of a message in the running app.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Picture {
    /// The digest it is asked for by.
    pub digest: String,
    /// The page of the app it is of.
    pub page: String,
    /// Whether that page shows the whole text.
    pub whole: bool,
}

impl Picture {
    /// Where a browser loads it from.
    #[must_use]
    pub fn address(&self) -> String {
        format!("/api/picture?digest={}", escaped(&self.digest))
    }
}

/// A term of the glossary.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Term {
    /// The term, as the source writes it.
    pub source: String,
    /// The translation the text must have.
    #[serde(default, rename = "use")]
    pub required: Option<String>,
    /// Whether it stays as it is.
    #[serde(default)]
    pub keep: bool,
    /// Translations the text must not have.
    #[serde(default, rename = "forbid")]
    pub forbidden: Vec<String>,
    /// What it means.
    #[serde(default)]
    pub note: Option<String>,
    /// What a translator into the language should know of it.
    #[serde(default)]
    pub locale_note: Option<String>,
}

/// An earlier translation of a text like the message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Remembered {
    /// How alike the two sources are, from 0 to 100.
    pub score: u8,
    /// The source that was translated.
    pub source: Vec<Text>,
    /// Its translation, with the message's placeholders put in.
    pub translation: Vec<Text>,
}

/// A place in the code that uses the message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Usage {
    /// The file.
    pub file: String,
    /// The line, counted from one.
    pub line: u32,
    /// The component, screen or function it is in.
    #[serde(default)]
    pub component: Option<String>,
    /// The code around it.
    #[serde(default)]
    pub snippet: Option<Snippet>,
}

/// Lines of code.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Snippet {
    /// The lines.
    pub code: String,
}

/// What came of asking the engines for a translation.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "outcome", rename_all = "lowercase")]
pub enum Suggestion {
    /// One passed the checks.
    Proposed {
        /// Who proposed it.
        engine: String,
        /// Its texts.
        texts: Vec<Text>,
        /// What the checks warned of.
        warnings: Vec<Found>,
    },
    /// None did.
    Failed {
        /// The last there was, to start from.
        texts: Option<Vec<Text>>,
        /// What the checks found in it.
        problems: Vec<Found>,
        /// Each engine that proposed nothing, and why.
        silent: Vec<Silent>,
    },
    /// No engine is asked for this language.
    Unasked,
}

/// An engine that proposed nothing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Silent {
    /// The engine, by its id.
    pub engine: String,
    /// Why, in words.
    pub why: String,
}

/// What somebody said of a message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Comment {
    /// Who, by their id.
    pub by: String,
    /// What they are called, where the server knows another name than the id.
    #[serde(default)]
    pub name: Option<String>,
    /// When.
    pub at: String,
    /// What.
    pub text: String,
}

/// What was done to a message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Event {
    /// Who did it: `person:<id>` or `engine:<id>`.
    pub by: String,
    /// What they are called, where the server knows another name than the id.
    #[serde(default)]
    pub name: Option<String>,
    /// When.
    pub at: String,
    /// Where it stood after.
    pub state: String,
    /// Whether its text was written, and not only moved.
    pub wrote: bool,
}

/// A key in conflict, with what it may be settled as: a choice of where its
/// translation stands, or a side of a message the files and the store each
/// changed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Conflict {
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// What is in conflict.
    pub what: String,
    /// Each way to settle one of where a translation stands.
    pub choices: Vec<Choice>,
    /// What each side holds, for a message both changed.
    #[serde(default)]
    pub sides: Vec<Side>,
}

/// What one side of a conflict holds.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Side {
    /// Which it is.
    pub side: Which,
    /// What settling it so names: none for one nobody can take.
    pub id: Option<String>,
    /// Its texts, or none where the message is gone there.
    pub texts: Option<Vec<Text>>,
    /// Where it stands, where that is recorded.
    pub state: Option<String>,
    /// Who made the last move, where a record says.
    pub by: Option<String>,
    /// What they are called, where the server knows another name than the id.
    #[serde(default)]
    pub name: Option<String>,
    /// When.
    pub at: Option<String>,
}

/// Which side of a conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Which {
    /// What the files and the store last agreed on.
    Base,
    /// The project's files.
    File,
    /// The store, which the editor shows.
    Store,
}

/// One way to settle a conflict.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Choice {
    /// What settling it so names.
    pub id: String,
    /// The state it names.
    pub state: String,
    /// Who made the move, where a record says.
    pub by: Option<String>,
    /// What they are called, where the server knows another name than the id.
    #[serde(default)]
    pub name: Option<String>,
    /// When.
    pub at: Option<String>,
    /// Whether it is what the catalog's own file says.
    pub file: bool,
    /// Whether it is of the text there now.
    pub current: bool,
}

/// Where a key that was in conflict stands.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Settled {
    /// The state.
    pub state: String,
    /// Whether the editor shows the side it had until the next sync.
    #[serde(default)]
    pub waits: bool,
}

/// What to do with many messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Each moved to the last state of the workflow.
    Approve,
    /// Each marked outdated.
    Outdated,
}

/// One of many messages, as it was seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Seen {
    /// The path of its catalog.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The version it was seen at.
    pub seen: String,
}

/// One of many messages, to translate again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spot {
    /// The path of its catalog.
    pub path: String,
    /// Its key.
    pub key: String,
}

/// What came of each of many messages.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Done {
    /// Each, in their order.
    pub outcomes: Vec<Each>,
}

/// What came of one of them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Each {
    /// The path of its catalog.
    pub path: String,
    /// Its key.
    pub key: String,
    /// What came of it.
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// The ways to sign in, as `GET /auth/ways` answers them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ways {
    /// Each by its name in `reef.toml`.
    pub ways: Vec<String>,
    /// What each that is a provider's is called.
    #[serde(default)]
    pub providers: BTreeMap<String, String>,
}

impl Ways {
    /// Whether a link is mailed to whoever asks for one.
    #[must_use]
    pub fn mailed(&self) -> bool {
        self.ways.iter().any(|way| way == "magic-link")
    }

    /// The providers people sign in at, in the order they are offered: what
    /// each is called, and the address a browser is sent to it from.
    pub fn provided(&self) -> impl Iterator<Item = (&str, String)> {
        self.ways.iter().filter_map(|way| {
            let name = self.providers.get(way)?;
            Some((name.as_str(), format!("/auth/with/{}", escaped(way))))
        })
    }

    /// Whether a passkey somebody added signs them in.
    #[must_use]
    pub fn passkeys(&self) -> bool {
        self.ways.iter().any(|way| way == "passkey")
    }

    /// Whether an invite signs somebody in.
    #[must_use]
    pub fn invited(&self) -> bool {
        self.ways.iter().any(|way| way == "invite")
    }
}

/// Somebody, and the roles they hold: whoever is signed in, or whom a link
/// signs in. An invite says who it is for by a `name` alone, whoever it let
/// in has an `id` too, and anybody else an `id` alone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Somebody {
    /// The id what they do is recorded by.
    #[serde(default)]
    pub id: String,
    /// What their invite calls them.
    #[serde(default)]
    pub name: Option<String>,
    /// The roles they hold in every language.
    pub roles: Vec<String>,
    /// The roles they hold in one language besides.
    pub locales: BTreeMap<String, Vec<String>>,
    /// Until when an invite lets them in, where one does.
    #[serde(default)]
    pub until: Option<String>,
    /// What they may give by an invite, where they may make one.
    #[serde(default)]
    pub invites: Option<Gives>,
    /// What an access key of theirs may be for, where they may make one.
    #[serde(default)]
    pub keys: Option<Opens>,
    /// Whether they may add a passkey.
    #[serde(default)]
    pub passkeys: bool,
}

/// What an answer holds that nothing prints.
pub(crate) fn secret<'de, D: Deserializer<'de>>(from: D) -> Result<Secret<String>, D::Error> {
    String::deserialize(from).map(Secret::new)
}

/// Who uses the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// Whoever uses this machine: `reef edit` signs nobody in, and has no
    /// route of the sign-in.
    Here,
    /// Somebody who signed in.
    Signed(Box<Somebody>),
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
    pub(crate) fn get(path: &str) -> Self {
        Self {
            method: "GET",
            path: path.to_owned(),
            body: None,
        }
    }

    pub(crate) fn sent(method: &'static str, path: &str, body: &serde_json::Value) -> Self {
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

    /// What `route` answers of the message at `place`.
    fn of(route: &str, place: &Place) -> Self {
        Self::get(&format!(
            "{route}?locale={}&path={}&key={}",
            escaped(&place.locale),
            escaped(&place.path),
            escaped(&place.key)
        ))
    }

    /// The message at `place`.
    #[must_use]
    pub fn message(place: &Place) -> Self {
        Self::of("/api/message", place)
    }

    /// What is shown beside the message at `place`.
    #[must_use]
    pub fn context(place: &Place) -> Self {
        Self::of("/api/message/context", place)
    }

    /// What was said of the message at `place`.
    #[must_use]
    pub fn comments(place: &Place) -> Self {
        Self::of("/api/message/comments", place)
    }

    /// What was done to the message at `place`.
    #[must_use]
    pub fn history(place: &Place) -> Self {
        Self::of("/api/message/history", place)
    }

    /// `text` said of the message at `place`.
    #[must_use]
    pub fn comment(place: &Place, text: &str) -> Self {
        let body = json!({
            "locale": place.locale, "path": place.path, "key": place.key, "text": text,
        });
        Self::sent("POST", "/api/message/comments", &body)
    }

    /// The engines asked for a translation of the message at `place`, which
    /// may cost money: only a button of its own sends it.
    #[must_use]
    pub fn suggest(place: &Place) -> Self {
        let body = json!({ "locale": place.locale, "path": place.path, "key": place.key });
        Self::sent("POST", "/api/message/suggest", &body)
    }

    /// The conflicts of `locale`.
    #[must_use]
    pub fn conflicts(locale: &str) -> Self {
        Self::get(&format!("/api/conflicts?locale={}", escaped(locale)))
    }

    /// The conflict of the message at `place` settled as the choice `id`.
    #[must_use]
    pub fn settle(place: &Place, id: &str) -> Self {
        let body = json!({
            "locale": place.locale, "path": place.path, "key": place.key, "choice": id,
        });
        Self::sent("POST", "/api/conflicts/settle", &body)
    }

    /// `act` done with each of `messages` in `locale`.
    #[must_use]
    pub fn bulk(locale: &str, act: Act, messages: &[Seen]) -> Self {
        let action = match act {
            Act::Approve => "approve",
            Act::Outdated => "outdated",
        };
        let body = json!({ "locale": locale, "action": action, "messages": messages });
        Self::sent("POST", "/api/bulk", &body)
    }

    /// `messages` of `locale` translated again by the engines, which may cost
    /// money: only a question somebody answered sends it.
    #[must_use]
    pub fn again(locale: &str, messages: &[Spot]) -> Self {
        let body = json!({ "locale": locale, "messages": messages });
        Self::sent("POST", "/api/translate", &body)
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

/// An answer, as it came: its status and its body. It shows no body, as that
/// of an invite just made has its link.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer {
    /// The status.
    pub status: u16,
    /// The body.
    pub body: String,
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "answered {}", self.status)
    }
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
/// nobody, that the sign-in knows nobody, that somebody signed in too long ago
/// for what they ask, and that there is no session, or it was left unused or is
/// too old. A 401 that says none of them is another's, as a proxy's, and signing
/// in again mends none of it.
const SIGNED_OUT: [&str; 6] = [
    "REEF-SERVER-1",
    "REEF-AUTH-1",
    "REEF-AUTH-7",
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
    /// Whether it is that nobody is signed in, or not lately enough: what
    /// signing in again mends.
    pub signed_out: bool,
    /// Whether it is that the server keeps no store, where comments and
    /// history are: as `reef edit` is, and no fault of anything.
    pub storeless: bool,
}

/// The code that says the server has no store.
const STORELESS: &str = "REEF-SERVER-12";

impl Trouble {
    /// `what` stands in the way, and `todo` about it: a refusal that is an
    /// answer of its own.
    #[must_use]
    pub const fn said(what: String, todo: String) -> Self {
        Self {
            status: None,
            what,
            todo,
            signed_out: false,
            storeless: false,
        }
    }

    /// That nothing answered at all.
    #[must_use]
    pub fn unanswered() -> Self {
        Self::said(
            "Reef does not answer.".to_owned(),
            "See that it is running and that you are online, and try again.".to_owned(),
        )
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
        let storeless = said.as_ref().is_some_and(|said| said.code == STORELESS);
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
            storeless,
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
