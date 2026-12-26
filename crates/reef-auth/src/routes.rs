//! What the editor asks of the sign-in.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `GET /auth/ways` | the ways to sign in, to anybody |
//! | `GET /auth/me` | who is signed in, and the roles they hold |
//! | `POST /auth/link` | a sign-in link asked for: the same answer whoever the address is of |
//! | `POST /auth/link/check` | whom a sign-in link signs in, with nothing spent |
//! | `POST /auth/link/open` | a session begun, and the link spent |
//! | `POST /auth/invite/check` | whom an invite lets in |
//! | `POST /auth/invite/open` | a session begun |
//! | `POST /auth/out` | the session ended |
//! | `POST /auth/out/everywhere` | every session of whoever is signed in ended |
//! | `GET /api/invites` | the invites an admin may see |
//! | `POST /api/invites` | an invite made, and its link, which is shown this once |
//! | `POST /api/invites/revoke` | an invite revoked |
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
use std::time::Duration;

use http::header::SET_COOKIE;
use http::{HeaderMap, HeaderValue, StatusCode};
use lunarlight_http::SetCookie;
use lunarlight_moth::{App, Extract, Holds, Incoming, Json, Peer, Response};
use lunarlight_moth_auth::{AuthRefusal, Csrf, Followed, SameOrigin, Session, Started};
use lunarlight_problem::Problem;
use lunarlight_secret::Secret;
use reef_config::SignIn;
use reef_model::{Locale, Role};
use reef_workflow::Person;
use serde::{Deserialize, Serialize};

use crate::gate::{self, Gate};
use crate::invite::{Invite, MOST_DAYS, is_invited, named};
use crate::problem::{self, Refused};

/// The most characters of an invite's name.
const MOST_NAME: usize = 100;

/// The days an invite stands unless its maker says.
const DAYS: u16 = 30;

/// `app`, with the routes above.
pub(crate) fn on<C>(app: App<C>) -> Result<App<C>, Box<dyn Error>>
where
    C: Holds<Csrf> + Send + Sync + 'static,
{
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

/// The gate a request passed, which its admission put beside it.
struct Passed(Arc<Gate>);

impl<C> Extract<C> for Passed {
    type Refused = Problem;

    fn extract(incoming: &Incoming, _: &Arc<C>) -> Result<Self, Problem> {
        let gate = incoming.extensions().get::<Arc<Gate>>().cloned();
        gate.map(Self).ok_or_else(problem::nobody)
    }
}

/// Who is signed in, where somebody is.
struct Signed(Option<Person>);

impl<C> Extract<C> for Signed {
    type Refused = Infallible;

    fn extract(incoming: &Incoming, _: &Arc<C>) -> Result<Self, Infallible> {
        Ok(Self(incoming.extensions().get::<Person>().cloned()))
    }
}

/// The ways to sign in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ways {
    /// Each by its name in `[editor] auth`, in the order it is offered.
    pub ways: Vec<&'static str>,
}

async fn ways(Passed(gate): Passed) -> Json<Ways> {
    let ways = gate.ways().iter().map(|way| way.name()).collect();
    Json(Ways { ways })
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

/// Who is signed in, asked of the session itself, so that a store that does
/// not answer is told from nobody.
async fn me(Passed(gate): Passed, session: Session) -> Result<Json<Somebody>, Refused> {
    let person = gate.person(session.subject()).await?;
    Ok(Json(person.ok_or_else(problem::nobody)?.into()))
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
    offered(&gate, SignIn::MagicLink)?;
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
    offered(&gate, SignIn::MagicLink)?;
    let followed = Followed::carrying(Secret::new(carried.token), &headers);
    Ok(Json(gate.check(&followed).await?.into()))
}

async fn open(
    Passed(gate): Passed,
    _: SameOrigin,
    headers: HeaderMap,
    Json(carried): Json<Carried>,
) -> Result<Response, Refused> {
    offered(&gate, SignIn::MagicLink)?;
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
    offered(&gate, SignIn::Invite)?;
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
    offered(&gate, SignIn::Invite)?;
    let invite = gate.invited(&Secret::new(carried.token)).await?;
    Ok(begun(&gate.enter(&invite, &headers).await?)?)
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

/// The invites whoever asks may see: an admin those that give a role in the
/// languages they run.
async fn invites(
    Passed(gate): Passed,
    Signed(person): Signed,
) -> Result<Json<Vec<Invite>>, Refused> {
    let person = person.ok_or_else(problem::nobody)?;
    let mut invites = gate.invites().all().await?;
    invites.retain(|invite| governs(&gate, &person, &invite.person()));
    Ok(Json(invites))
}

/// The invite somebody asks for.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wanted {
    name: String,
    #[serde(default)]
    roles: Vec<String>,
    #[serde(default)]
    locales: BTreeMap<String, Vec<String>>,
    #[serde(default = "month")]
    days: u16,
}

/// How long an invite stands unless its maker says.
const fn month() -> u16 {
    DAYS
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
    offered(&gate, SignIn::Invite)?;
    let person = person.ok_or_else(problem::nobody)?;
    let (name, lasts) = checked(&gate, &wanted)?;
    let at = gate.now();
    let invite = Invite {
        id: gate.drawn()?,
        name,
        roles: wanted.roles,
        locales: wanted.locales,
        by: person.id.clone(),
        at,
        until: at.checked_add(lasts).map_err(|_| unlasting())?,
        revoked: None,
    };
    let given = invite.person();
    if !governs(&gate, &person, &given) || !gives(&gate, &person, &given) {
        return Err(problem::ungoverned().into());
    }
    let link = gate.link(&invite, lasts).await?;
    if !gate.invites().add(&invite).await? {
        return Err(AuthRefusal::Unrandom.into());
    }
    let link = link.expose().clone();
    Ok((StatusCode::CREATED, Json(Made { invite, link })))
}

/// Which invite.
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
    let seen = held.filter(|invite| governs(&gate, &person, &invite.person()));
    let invite = seen.ok_or_else(problem::unknown)?;
    let revoked = gate.invites().revoke(&invite.id, gate.now()).await?;
    Ok(Json(revoked.ok_or_else(problem::unknown)?))
}

/// That the project offers `way`.
fn offered(gate: &Gate, way: SignIn) -> Result<(), Problem> {
    if gate.offers(way) {
        Ok(())
    } else {
        Err(problem::unoffered(way.name()))
    }
}

/// Whether `person` runs every language `given` holds a role in: an admin
/// whom `reef.toml` names. Nobody who was invited runs an invite, or one who
/// was let in for a day would let in others for a year.
fn governs(gate: &Gate, person: &Person, given: &Person) -> bool {
    let admin = Role::new(Role::ADMIN);
    let everywhere = gate.holds(&person.roles.everywhere, &admin);
    let somewhere = given.roles.everywhere.is_empty() && !given.roles.locales.is_empty();
    let mut locales = given.roles.locales.keys();
    let theirs = somewhere && locales.all(|locale| gate.holds(&person.roles.of(locale), &admin));
    !is_invited(&person.id) && (everywhere || theirs)
}

/// Whether `person` holds every role `given` does, where it does: an admin
/// gives no role they do not have, which a workflow may keep from them.
fn gives(gate: &Gate, person: &Person, given: &Person) -> bool {
    let everywhere = &given.roles.everywhere;
    let all = |held: &[Role], roles: &[Role]| roles.iter().all(|role| gate.holds(held, role));
    all(&person.roles.everywhere, everywhere)
        && given
            .roles
            .locales
            .iter()
            .all(|(locale, roles)| all(&person.roles.of(locale), roles))
}

/// What `wanted` names its person, and how long it stands, where it is an
/// invite.
fn checked(gate: &Gate, wanted: &Wanted) -> Result<(String, Duration), Problem> {
    let name = wanted.name.trim();
    if name.is_empty() || name.chars().count() > MOST_NAME || name.contains(char::is_control) {
        return Err(problem::unmade(format!(
            "An invite names who it is for, in up to {MOST_NAME} characters"
        )));
    }
    for tag in wanted.locales.keys() {
        let locale = tag.parse::<Locale>().ok();
        if !locale.is_some_and(|locale| gate.translates(&locale)) {
            return Err(problem::unmade(format!(
                "`{tag}` is not a language the project is translated into"
            )));
        }
    }
    let given: Vec<Role> = named(&wanted.roles)
        .into_iter()
        .chain(wanted.locales.values().flat_map(|roles| named(roles)))
        .collect();
    if let Some(role) = given.iter().find(|role| !gate.has(role)) {
        return Err(problem::unmade(format!(
            "The workflow has no role `{role}`"
        )));
    }
    if given.is_empty() || wanted.locales.values().any(Vec::is_empty) {
        return Err(problem::unmade("An invite gives a role wherever it opens"));
    }
    if !(1..=MOST_DAYS).contains(&wanted.days) {
        return Err(unlasting());
    }
    Ok((name.to_owned(), gate::days(wanted.days)))
}

/// That an invite does not stand as long as was asked.
fn unlasting() -> Problem {
    problem::unmade(format!("An invite stands from 1 to {MOST_DAYS} days"))
}

/// The answer to a sign-in: nothing but the session's cookie.
fn begun(started: &Started) -> Result<Response, AuthRefusal> {
    let mut response = empty();
    started.set(&mut response)?;
    Ok(response)
}

/// The answer to a sign-out: nothing but the cookie that takes the session
/// from the browser. The session is ended whether or not it does.
fn ended(cookie: &SetCookie) -> Response {
    let mut response = empty();
    // A cookie `lunarlight-moth-auth` makes is one a header holds as it is.
    if let Ok(value) = HeaderValue::from_str(&cookie.header().expose()) {
        response.headers_mut().append(SET_COOKIE, value);
    }
    response
}

/// An answer with no body.
fn empty() -> Response {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = StatusCode::NO_CONTENT;
    response
}

#[cfg(test)]
mod tests;
