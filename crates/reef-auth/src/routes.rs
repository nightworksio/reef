//! What the editor asks of the sign-in.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `GET /auth/ways` | the ways to sign in, to anybody |
//! | `GET /auth/with/{way}` | the browser sent to a provider the project offers |
//! | `GET /auth/with/{way}/back` | the browser that came back from it, signed in or told why not |
//! | `GET /auth/me` | who is signed in, the roles they hold and what they may give by an invite |
//! | `POST /auth/link` | a sign-in link asked for: the same answer whoever the address is of |
//! | `POST /auth/link/check` | whom a sign-in link signs in, with nothing spent |
//! | `POST /auth/link/open` | a session begun, and the link spent |
//! | `POST /auth/invite/check` | whom an invite lets in |
//! | `POST /auth/invite/open` | a session begun |
//! | `POST /auth/passkey` | the challenge a passkey signs in with |
//! | `POST /auth/passkey/open` | a session begun for whoever the passkey is of |
//! | `POST /auth/out` | the session ended |
//! | `POST /auth/out/everywhere` | every session of whoever is signed in ended |
//! | `GET /api/invites` | the invites an admin may see |
//! | `POST /api/invites` | an invite made, and its link, which is shown this once |
//! | `POST /api/invites/revoke` | an invite revoked |
//! | `GET /api/keys` | the access keys of whoever is signed in |
//! | `POST /api/keys` | an access key made, which is shown this once |
//! | `POST /api/keys/revoke` | an access key revoked |
//! | `GET /api/passkeys` | the passkeys of whoever is signed in |
//! | `POST /api/passkeys` | the challenge a passkey is added with |
//! | `POST /api/passkeys/keep` | the passkey the browser made, kept |
//! | `POST /api/passkeys/remove` | a passkey taken away, and what was signed in with one ended |
//!
//! The routes of passkeys are there where `auth` offers them, and those of keys where `[mcp]` serves assistants over HTTP.
//!
//! No link signs anybody in as it is opened: it opens a page of the editor,
//! which asks `check` and shows whom it would sign in, and its button sends
//! `open`. So a mail scanner that follows a link spends none, and nobody is
//! signed in to another's account by a link they were sent without seeing
//! so. Every `POST` takes [`SameOrigin`]: one sent from a page of another
//! site is refused.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::error::Error;
use std::sync::Arc;

use http::header::{CACHE_CONTROL, CONTENT_TYPE, LOCATION, SET_COOKIE};
use http::{HeaderMap, HeaderValue, StatusCode};
use lunarlight_http::SetCookie;
use lunarlight_moth::{App, Body, Extract, Holds, Incoming, Json, Peer, Response, Wiring};
use lunarlight_moth_auth::{Callback, SameOrigin, Session};
use lunarlight_problem::Problem;
use lunarlight_secret::Secret;
use lunarlight_signin::{Asked, Csrf, Followed, SignInRefusal, Started};
use reef_config::SignIn;
use reef_model::Role;
use reef_workflow::Person;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::gate::{Gate, guarded};
use crate::held::{ListedKey, Opens, WantedKey};
use crate::invite::{Invite, Kept};
use crate::make::{self, Gives, HOST_MAKER, Maker, Wanted};
use crate::passkey::{AddedPasskey, ListedPasskey};
use crate::problem::{self, Refused};
use crate::provider::{Door, Turned};

/// `app`, with the routes above, and those of each provider of `doors`.
pub(crate) fn on<C>(mut app: App<C>, doors: &[Arc<Door>]) -> Result<App<C>, Box<dyn Error>>
where
    C: Holds<Csrf> + Send + Sync + 'static,
{
    for door in doors {
        let (out, back) = (Arc::clone(door), Arc::clone(door));
        let leave = move |gate: Passed, peer: Option<Peer>| leave_for(Arc::clone(&out), gate, peer);
        let come = move |gate: Passed, callback: Callback, headers: HeaderMap| {
            come_back(Arc::clone(&back), gate, callback, headers)
        };
        app = app.get(&door.path(), leave)?.get(&door.back(), come)?;
    }
    Ok(app
        .get("/auth/ways", ways)?
        .get("/auth/me", me)?
        .post("/auth/link", ask)?
        .post("/auth/link/check", check)?
        .post("/auth/link/open", open)?
        .post("/auth/invite/check", invited)?
        .post("/auth/invite/open", enter)?
        .post("/auth/out", out)?
        .post("/auth/out/everywhere", out_everywhere)?
        .get("/api/invites", invites)?
        .post("/api/invites", invite)?
        .post("/api/invites/revoke", revoke)?)
}

/// `app`, with the routes of the passkeys people add and sign in with.
pub(crate) fn for_passkeys<C>(app: App<C>) -> Result<App<C>, Box<dyn Error>>
where
    C: Holds<Csrf> + Send + Sync + 'static,
{
    Ok(app
        .post("/auth/passkey", challenge)?
        .post("/auth/passkey/open", open_by_passkey)?
        .get("/api/passkeys", passkeys)?
        .post("/api/passkeys", add_passkey)?
        .post("/api/passkeys/keep", keep_passkey)?
        .post("/api/passkeys/remove", remove_passkey)?)
}

/// A ceremony begun: what the browser is asked, and the cookie that names it.
fn asked(asked: &Asked) -> Response {
    let mut response = json_of(asked.options().as_bytes().to_vec());
    put(&mut response, asked.cookie());
    response
}

/// An answer of `json`, which no browser keeps.
fn json_of(json: Vec<u8>) -> Response {
    let mut response = Response::new(json);
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn challenge(
    Passed(gate): Passed,
    _: SameOrigin,
    peer: Option<Peer>,
) -> Result<Response, Refused> {
    Ok(asked(&gate.challenged(peer).await?))
}

/// What the browser answered a ceremony with, as its `toJSON()` writes it.
async fn open_by_passkey(
    Passed(gate): Passed,
    _: SameOrigin,
    headers: HeaderMap,
    Body(response): Body,
) -> Result<Response, Refused> {
    let (started, cleared) = gate.opened_by_passkey(&headers, &response).await?;
    let mut response = begun(&started)?;
    put(&mut response, &cleared);
    Ok(response)
}

async fn passkeys(
    Passed(gate): Passed,
    session: Session,
) -> Result<Json<Vec<ListedPasskey>>, Refused> {
    Ok(Json(gate.passkeys_of(&session).await?))
}

/// What a passkey is to be called.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Called {
    name: String,
}

async fn add_passkey(
    Passed(gate): Passed,
    _: SameOrigin,
    session: Session,
    Json(called): Json<Called>,
) -> Result<Response, Refused> {
    Ok(asked(&gate.adding(&session, &called.name).await?))
}

async fn keep_passkey(
    Passed(gate): Passed,
    _: SameOrigin,
    session: Session,
    headers: HeaderMap,
    Json(added): Json<AddedPasskey>,
) -> Result<Response, Refused> {
    let (listed, cleared) = gate.added(&session, &headers, &added).await?;
    let made = serde_json::to_vec(&listed).unwrap_or_default();
    let mut response = json_of(made);
    *response.status_mut() = StatusCode::CREATED;
    put(&mut response, &cleared);
    Ok(response)
}

async fn remove_passkey(
    Passed(gate): Passed,
    _: SameOrigin,
    session: Session,
    Json(named): Json<Named>,
) -> Result<StatusCode, Refused> {
    gate.remove_passkey(&session, &named.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `app`, with the routes of the access keys people make for an assistant.
pub(crate) fn for_assistants<C>(app: App<C>) -> Result<App<C>, Box<dyn Error>>
where
    C: Holds<Csrf> + Send + Sync + 'static,
{
    Ok(app
        .get("/api/keys", keys)?
        .post("/api/keys", key)?
        .post("/api/keys/revoke", drop_key)?)
}

async fn keys(Passed(gate): Passed, session: Session) -> Result<Json<Vec<ListedKey>>, Refused> {
    Ok(Json(gate.listed(&session).await?))
}

/// A key made in a session of the browser alone: a key makes no other.
async fn key(
    Passed(gate): Passed,
    _: SameOrigin,
    session: Session,
    Json(wanted): Json<WantedKey>,
) -> Result<(StatusCode, Json<Value>), Refused> {
    let (secret, key) = gate.key(&session, wanted).await?;
    // The one answer that holds the key itself.
    let made = json!({ "secret": secret.expose(), "key": key });
    Ok((StatusCode::CREATED, Json(made)))
}

async fn drop_key(
    Passed(gate): Passed,
    _: SameOrigin,
    session: Session,
    Json(named): Json<Named>,
) -> Result<StatusCode, Refused> {
    gate.drop_key(&session, &named.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The gate a request passed, which [`Gate::guard`] put beside it.
struct Passed(Arc<Gate>);

impl<C> Extract<C> for Passed {
    type Refused = Problem;

    fn wiring() -> Wiring {
        guarded()
    }

    fn extract(incoming: &Incoming, _: &Arc<C>) -> Result<Self, Problem> {
        let gate = incoming.extensions().get::<Arc<Gate>>().cloned();
        gate.map(Self).ok_or_else(problem::nobody)
    }
}

/// Who is signed in, where somebody is.
struct Signed(Option<Person>);

impl<C> Extract<C> for Signed {
    type Refused = Infallible;

    fn wiring() -> Wiring {
        guarded()
    }

    fn extract(incoming: &Incoming, _: &Arc<C>) -> Result<Self, Infallible> {
        Ok(Self(incoming.extensions().get::<Person>().cloned()))
    }
}

/// The ways to sign in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ways {
    /// Each by its name in `[editor] auth`, in the order it is offered.
    pub ways: Vec<&'static str>,
    /// Those of them that are a provider's, and what each is called.
    pub providers: BTreeMap<&'static str, String>,
}

async fn ways(Passed(gate): Passed) -> Json<Ways> {
    let called = |door: &Door| (door.way().name(), door.name().to_owned());
    Json(Ways {
        ways: gate.ways().iter().map(|way| way.name()).collect(),
        providers: gate.doors().map(called).collect(),
    })
}

/// The browser sent to the provider of `door`, or told why it is not.
async fn leave_for(door: Arc<Door>, Passed(gate): Passed, peer: Option<Peer>) -> Response {
    let begun = door.begin(gate.ports(), peer).await;
    begun.unwrap_or_else(|refused| turned(&door, &refused.into()))
}

/// The browser that came back from the provider of `door`, signed in and sent
/// to the messages, or told why it is not. It is a page somebody is looking
/// at, so each answer sends it to one of the editor's.
async fn come_back(
    door: Arc<Door>,
    Passed(gate): Passed,
    callback: Callback,
    headers: HeaderMap,
) -> Response {
    let entered = gate.admit(&door, &callback, &headers).await;
    let entered = entered.and_then(|(started, cleared)| {
        let mut response = sent(HOME);
        started.set(&mut response)?;
        put(&mut response, &cleared);
        Ok(response)
    });
    entered.unwrap_or_else(|why| turned(&door, &why))
}

/// Where whoever signed in is sent.
const HOME: &str = "/";

/// The browser sent to the page to sign in on, which says `why` in words of
/// its own. The log is told more, where whoever runs the server can do
/// something about it.
fn turned(door: &Door, why: &Turned) -> Response {
    door.log(why);
    sent(why.page())
}

/// The browser sent on to the editor's own page at `path`.
fn sent(path: &'static str) -> Response {
    let mut response = empty();
    *response.status_mut() = StatusCode::SEE_OTHER;
    let headers = response.headers_mut();
    headers.insert(LOCATION, HeaderValue::from_static(path));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Somebody, and the roles they hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Somebody {
    /// The id they are known by.
    pub id: String,
    /// The roles they hold in every language.
    pub roles: Vec<String>,
    /// The roles they hold in one language besides.
    pub locales: BTreeMap<String, Vec<String>>,
}

impl From<Person> for Somebody {
    fn from(person: Person) -> Self {
        let text = |roles: &[Role]| roles.iter().map(ToString::to_string).collect();
        let locales = person.roles.locales.iter();
        Self {
            id: person.id,
            roles: text(&person.roles.everywhere),
            locales: locales
                .map(|(locale, roles)| (locale.to_string(), text(roles)))
                .collect(),
        }
    }
}

/// Whoever is signed in, as they are told of themselves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Me {
    /// Who, and the roles they hold.
    #[serde(flatten)]
    pub somebody: Somebody,
    /// What their invite calls them, where one let them in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What they may give by an invite, where they may make one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invites: Option<Gives>,
    /// What an access key of theirs may be for, where assistants are served.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<Opens>,
    /// Whether they may add a passkey, which is said where they may.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub passkeys: bool,
}

/// Who is signed in, asked of the session itself, so that a store that does
/// not answer is told from nobody.
async fn me(Passed(gate): Passed, session: Session) -> Result<Json<Me>, Refused> {
    let person = gate.person(session.subject()).await?;
    let person = person.ok_or_else(problem::nobody)?;
    let mut names = gate.names()([person.id.clone()].into()).await;
    Ok(Json(Me {
        name: names.remove(&person.id),
        invites: gate.gives_by_invite(&person),
        keys: gate.opens(&person),
        passkeys: gate.passkeys().is_some(),
        somebody: person.into(),
    }))
}

/// Who asks for a sign-in link.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Address {
    email: String,
}

async fn ask(
    Passed(gate): Passed,
    _: SameOrigin,
    peer: Option<Peer>,
    Json(asked): Json<Address>,
) -> Result<StatusCode, Refused> {
    make::offered(&gate, SignIn::MagicLink)?;
    gate.send(&asked.email, peer).await?;
    Ok(StatusCode::ACCEPTED)
}

/// The token of a link, as the page it opened reads it from its address.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Carried {
    token: String,
}

async fn check(
    Passed(gate): Passed,
    _: SameOrigin,
    headers: HeaderMap,
    Json(carried): Json<Carried>,
) -> Result<Json<Somebody>, Refused> {
    make::offered(&gate, SignIn::MagicLink)?;
    let followed = Followed::carrying(Secret::new(carried.token), &headers);
    Ok(Json(gate.check(&followed).await?.into()))
}

async fn open(
    Passed(gate): Passed,
    _: SameOrigin,
    headers: HeaderMap,
    Json(carried): Json<Carried>,
) -> Result<Response, Refused> {
    make::offered(&gate, SignIn::MagicLink)?;
    let followed = Followed::carrying(Secret::new(carried.token), &headers);
    Ok(begun(&gate.open(&followed).await?)?)
}

/// Whom an invite lets in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Welcome {
    /// Who it is for, as its maker calls them.
    pub name: String,
    /// The roles they hold in every language.
    pub roles: Vec<String>,
    /// The roles they hold in one language besides.
    pub locales: BTreeMap<String, Vec<String>>,
    /// Until when.
    pub until: jiff::Timestamp,
}

async fn invited(
    Passed(gate): Passed,
    _: SameOrigin,
    Json(carried): Json<Carried>,
) -> Result<Json<Welcome>, Refused> {
    make::offered(&gate, SignIn::Invite)?;
    let invite = gate.invited(&Secret::new(carried.token)).await?;
    Ok(Json(Welcome {
        name: invite.name,
        roles: invite.roles,
        locales: invite.locales,
        until: invite.until,
    }))
}

async fn enter(
    Passed(gate): Passed,
    _: SameOrigin,
    headers: HeaderMap,
    Json(carried): Json<Carried>,
) -> Result<Response, Refused> {
    make::offered(&gate, SignIn::Invite)?;
    let started = gate.enter(&Secret::new(carried.token), &headers).await?;
    Ok(begun(&started)?)
}

async fn out(Passed(gate): Passed, _: SameOrigin, session: Session) -> Result<Response, Refused> {
    Ok(ended(&gate.leave(&session, false).await?))
}

async fn out_everywhere(
    Passed(gate): Passed,
    _: SameOrigin,
    session: Session,
) -> Result<Response, Refused> {
    Ok(ended(&gate.leave(&session, true).await?))
}

/// An invite an admin may see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listed {
    /// The invite.
    #[serde(flatten)]
    pub invite: Invite,
    /// Whether it lets its person in now.
    pub stands: bool,
    /// Whether whoever runs the server made it, from its command line, and
    /// nobody `reef.toml` names: its `by` may be somebody's id too.
    pub host: bool,
}

/// The invites whoever asks may see: an admin those that give a role in the
/// languages they run.
async fn invites(
    Passed(gate): Passed,
    Signed(person): Signed,
) -> Result<Json<Vec<Listed>>, Refused> {
    let person = person.ok_or_else(problem::nobody)?;
    let mut invites = gate.invites().all().await?;
    invites.retain(|kept| gate.governs(&person, &kept.invite.person()));
    let listed = |kept: Kept| Listed {
        stands: gate.stands(&kept),
        host: kept.maker == HOST_MAKER,
        invite: kept.invite,
    };
    Ok(Json(invites.into_iter().map(listed).collect()))
}

/// An invite just made.
#[derive(Serialize)]
struct Made {
    invite: Invite,
    link: String,
}

async fn invite(
    Passed(gate): Passed,
    _: SameOrigin,
    Signed(person): Signed,
    Json(wanted): Json<Wanted>,
) -> Result<(StatusCode, Json<Made>), Refused> {
    make::offered(&gate, SignIn::Invite)?;
    let person = person.ok_or_else(problem::nobody)?;
    let (invite, link) = make::invite(&gate, wanted, &Maker::Person(person)).await?;
    let link = link.expose().clone();
    Ok((StatusCode::CREATED, Json(Made { invite, link })))
}

/// Which invite, or which key.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    id: String,
}

/// An invite revoked by an admin of what it opens: whom it let in is signed
/// in no more, from their next request on. One nobody may see is answered as
/// one there is not.
async fn revoke(
    Passed(gate): Passed,
    _: SameOrigin,
    Signed(person): Signed,
    Json(named): Json<Named>,
) -> Result<Json<Invite>, Refused> {
    let person = person.ok_or_else(problem::nobody)?;
    let held = gate.invites().get(&named.id).await?;
    let seen = held.filter(|kept| gate.governs(&person, &kept.invite.person()));
    seen.ok_or_else(problem::unknown)?;
    let revoked = gate.invites().revoke(&named.id, gate.now()).await?;
    Ok(Json(revoked.ok_or_else(problem::unknown)?.invite))
}

/// The answer to a sign-in: nothing but the session's cookie.
fn begun(started: &Started) -> Result<Response, SignInRefusal> {
    let mut response = empty();
    started.set(&mut response)?;
    Ok(response)
}

/// The answer to a sign-out: nothing but the cookie that takes the session
/// from the browser. The session is ended whether or not it does.
fn ended(cookie: &SetCookie) -> Response {
    let mut response = empty();
    put(&mut response, cookie);
    response
}

/// Sets `cookie` on `response`.
fn put(response: &mut Response, cookie: &SetCookie) {
    // A cookie `lunarlight-signin` makes is one a header holds as it is.
    if let Ok(value) = HeaderValue::from_str(&cookie.header().expose()) {
        response.headers_mut().append(SET_COOKIE, value);
    }
}

/// An answer with no body.
fn empty() -> Response {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = StatusCode::NO_CONTENT;
    response
}

#[cfg(test)]
mod tests;
