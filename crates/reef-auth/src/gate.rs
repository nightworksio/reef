//! The sign-in of one project: who is let in, and as whom.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use http::HeaderMap;
use http::request::Parts;
use jiff::tz::TimeZone;
use lunarlight_clock::Clock;
use lunarlight_crypto::{DynSigner, DynVerifier};
use lunarlight_http::SetCookie;
use lunarlight_moth::{Answered, App, Before, Extract, Holds, Need, Peer, Wiring};
use lunarlight_moth_auth::{AccessKey, AppAuth as _, Session};
use lunarlight_rand::Random;
use lunarlight_schedule::{Cron, Schedule};
use lunarlight_secret::Secret;
use lunarlight_signin::{
    AccessKeys, Callback, Csrf, Followed, LinkMail, LinkPorts, MagicLinks, Outbox, Sessions,
    SignInRefusal, Started, Unusable,
};
use lunarlight_store::{CurrentKv, PageSize, RecordError};
use lunarlight_token::{Expect, Keys, Kind, Mint, Signing, Token};
use reef_config::{Config, Member, SignIn, Workflow};
use reef_model::{Locale, Role};
use reef_store::Space;
use reef_workflow::Person;

use crate::held::{self, Holder, Use};
use crate::invite::{INVITE_PURPOSE, Invite, Invites, Kept, is_invited};
use crate::make::HOST_MAKER;
use crate::passkey::Passkeyed;
use crate::people::{self, People};
use crate::provider::{Door, Log, Reach, Turned};
use crate::routes;

/// The page of the editor a sign-in link opens, which asks before it signs
/// in.
const SIGN_IN: &str = "/sign-in";

/// The page of the editor an invite's link opens, which asks before it signs
/// in.
const INVITED: &str = "/invite";

/// The hex digits of an invite's id: 80 bits, drawn at random.
const DIGITS: usize = 20;

/// What a host hands over.
pub struct Ports {
    /// The origin people reach the editor at, such as
    /// `https://translate.example.com`.
    pub url: String,
    /// The project, whose sessions and invites are its own in a store that
    /// serves several.
    pub space: Space,
    /// Where sessions, spent links and invites are kept: a store whose reads
    /// are never old, or whoever signed out would be let in.
    pub kv: Arc<CurrentKv>,
    /// Now.
    pub clock: Arc<dyn Clock + Send>,
    /// Where an id is drawn from.
    pub random: Arc<dyn Random + Send>,
    /// The key a link is signed with.
    pub signing: Signing,
    /// The keys a link is read under: `signing`'s, and any it replaced whose
    /// links still stand.
    pub keys: Keys,
    /// What signs a link.
    pub signer: Arc<dyn DynSigner + Send>,
    /// What checks one.
    pub verifier: Arc<dyn DynVerifier + Send>,
    /// Where a sign-in link's mail waits until its request was answered, over
    /// what sends it.
    pub outbox: Outbox,
    /// What that mail says.
    pub mail: LinkMail,
}

impl fmt::Debug for Ports {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ports")
            .field("url", &self.url)
            .field("space", &self.space)
            .finish_non_exhaustive()
    }
}

/// The names being looked up of several people, by their ids.
pub type Naming = Pin<Box<dyn Future<Output = BTreeMap<String, String>> + Send>>;

/// Why a project's sign-in could not be put together.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Unready {
    /// `[editor] auth` offers a provider that [`Gate::reach`] was not told how
    /// to reach.
    Unreached(SignIn),
    /// A provider cannot be signed in at, for the reason beside it.
    Provider(SignIn, String),
    /// A setting the host handed over is none a sign-in is made with.
    Setting(SignInRefusal),
}

impl fmt::Display for Unready {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreached(way) => write!(
                f,
                "`auth` in `[editor]` offers `{}`, and nothing says how to reach it",
                way.name()
            ),
            Self::Provider(way, why) => {
                write!(f, "nobody can sign in with `{}`: {why}", way.name())
            }
            Self::Setting(refusal) => write!(f, "the sign-in cannot be set up: {refusal}"),
        }
    }
}

impl Error for Unready {}

impl From<SignInRefusal> for Unready {
    fn from(refusal: SignInRefusal) -> Self {
        Self::Setting(refusal)
    }
}

/// The sign-in of one project.
pub struct Gate {
    ways: Vec<SignIn>,
    workflow: Workflow,
    locales: Vec<Locale>,
    people: People,
    invites: Arc<Invites<Arc<CurrentKv>>>,
    sessions: Sessions,
    /// The access keys people make, where `[mcp]` serves assistants over HTTP.
    keys: AccessKeys,
    /// What one may be for: nothing where no assistant is served.
    opened: Vec<Use>,
    links: MagicLinks,
    /// The passkeys people add, where `auth` offers them.
    passkeys: Option<Passkeyed>,
    csrf: Csrf,
    doors: Vec<Arc<Door>>,
    ports: Ports,
}

impl fmt::Debug for Gate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gate")
            .field("ways", &self.ways)
            .field("ports", &self.ports)
            .finish_non_exhaustive()
    }
}

impl Gate {
    /// The sign-in `config` asks for, over what the host hands over.
    ///
    /// # Errors
    ///
    /// [`Unready::Setting`] where the url is no origin of `https`, or of
    /// `http` on this machine, or the keys do not read what `signing` signs.
    pub fn new(config: &Config, mut ports: Ports) -> Result<Self, Unready> {
        ports.url = origin(ports.url)?;
        let csrf = Csrf::new([ports.url.as_str()])?;
        let prefix = prefix(&ports.space);
        let callback = format!("{}{SIGN_IN}", ports.url);
        let (signing, keys) = (ports.signing.clone(), ports.keys.clone());
        let links = MagicLinks::new(signing, keys, &callback, ports.mail.clone())?;
        let sessions = Sessions::new()
            .prefix(&prefix)
            .idle(days(config.session.idle))
            .absolute(days(config.session.most));
        Ok(Self {
            keys: held::keys(sessions.clone(), &prefix)?,
            opened: held::opened(config),
            ways: config.auth.clone(),
            workflow: config.workflow.default.clone(),
            locales: config.project.locales.clone(),
            people: People::of(&config.people),
            invites: Arc::new(Invites::new(Arc::clone(&ports.kv), ports.space.clone())),
            sessions,
            passkeys: config
                .auth
                .contains(&SignIn::Passkey)
                .then(|| Passkeyed::new(&ports, &prefix))
                .transpose()?,
            links: links.prefix(&prefix),
            csrf,
            doors: Vec::new(),
            ports,
        })
    }

    /// It, signing people in at the providers `config` offers, each reached
    /// as `reaches` says. An `OpenID` provider is asked what it says of itself.
    /// `log` is told why somebody could not be signed in at one, and never
    /// who.
    ///
    /// # Errors
    ///
    /// [`Unready::Unreached`] where a provider that is offered is not in
    /// `reaches`, and [`Unready::Provider`] where one cannot be signed in at,
    /// as an `OpenID` provider that does not answer.
    pub async fn reach(
        mut self,
        config: &Config,
        mut reaches: BTreeMap<SignIn, Reach>,
        log: Log,
    ) -> Result<Self, Unready> {
        let place = (self.ports.url.as_str(), prefix(&self.ports.space));
        for (way, provider) in &config.providers {
            let reach = reaches.remove(way).ok_or(Unready::Unreached(*way))?;
            let place = (place.0, place.1.as_str());
            let door = Door::open(*way, provider, reach, place, Arc::clone(&log));
            self.doors.push(Arc::new(door.await?));
        }
        Ok(self)
    }

    /// The check that a request which changes something is the editor's own:
    /// what the host hands `reef-server`, so that both hold to one.
    #[must_use]
    pub fn csrf(&self) -> Csrf {
        self.csrf.clone()
    }

    /// `app`, signing people in: the [`routes`], whoever signed in put beside
    /// each request, as `reef-server`'s handlers read them, a link's mail sent
    /// once whoever asked for it was answered, and what is past its time
    /// removed from the store each hour, as anybody may begin a sign-in that
    /// they never finish.
    ///
    /// # Errors
    ///
    /// [`Unready::Unreached`] where a provider is offered that
    /// [`Gate::reach`] did not set up. None the routes meet, unless `app` has
    /// one of them already.
    pub fn guard<C>(self, app: App<C>) -> Result<App<C>, Box<dyn Error>>
    where
        C: Holds<Csrf> + Send + Sync + 'static,
    {
        let set_up = |way: &SignIn| self.doors.iter().any(|door| door.way() == *way);
        let mut offered = self.ways.iter().filter(|way| way.secret().is_some());
        if let Some(way) = offered.find(|way| !set_up(way)) {
            return Err(Unready::Unreached(*way).into());
        }
        let sessions = self.sessions.clone();
        let (kv, clock) = (Arc::clone(&self.ports.kv), Arc::clone(&self.ports.clock));
        let hourly = Schedule::new(Cron::parse(HOURLY)?, TimeZone::UTC);
        let every = (hourly, PageSize::new(PAGE)?);
        let doors = self.doors.clone();
        let assistants = !self.opened.is_empty();
        let passkeys = self.passkeys.is_some();
        let app = if assistants {
            app.access_keys(self.keys.clone(), Arc::clone(&kv), Arc::clone(&clock))
        } else {
            app
        };
        let app = app
            .sweep_sign_ins(sessions.clone(), Arc::clone(&kv), Arc::clone(&clock), every)?
            .sessions(sessions, kv, clock)
            .outbox(self.ports.outbox.clone())
            .before(Admitting(Arc::new(self)));
        let app = routes::on(app, &doors)?;
        let app = if passkeys {
            routes::for_passkeys(app)?
        } else {
            app
        };
        if assistants {
            routes::for_assistants(app)
        } else {
            Ok(app)
        }
    }

    /// What people are called, by their ids: what the host hands
    /// `reef-server`, so that what somebody did is shown by their name.
    ///
    /// Whoever was invited is called what their invite calls them, whether or
    /// not it still stands. One whose invite is gone, or could not be read, is
    /// left out, and so is everybody `reef.toml` names, whose id is their name.
    pub fn names(&self) -> impl Fn(BTreeSet<String>) -> Naming + Send + Sync + use<> {
        let invites = Arc::clone(&self.invites);
        move |ids| {
            let invites = Arc::clone(&invites);
            Box::pin(async move {
                let mut names = BTreeMap::new();
                for id in ids.into_iter().filter(|id| is_invited(id)) {
                    if let Ok(Some(kept)) = invites.get(&id).await {
                        names.insert(id, kept.invite.name);
                    }
                }
                names
            })
        }
    }

    /// The ways to sign in, in the order `reef.toml` offers them.
    pub(crate) fn ways(&self) -> &[SignIn] {
        &self.ways
    }

    /// The providers people sign in at.
    pub(crate) fn doors(&self) -> impl Iterator<Item = &Door> {
        self.doors.iter().map(AsRef::as_ref)
    }

    /// What the host handed over.
    pub(crate) const fn ports(&self) -> &Ports {
        &self.ports
    }

    pub(crate) fn offers(&self, way: SignIn) -> bool {
        self.ways.contains(&way)
    }

    pub(crate) fn now(&self) -> jiff::Timestamp {
        self.ports.clock.now()
    }

    pub(crate) const fn keys(&self) -> &AccessKeys {
        &self.keys
    }

    pub(crate) fn opened(&self) -> &[Use] {
        &self.opened
    }

    /// The passkeys people add, where `auth` offers them.
    pub(crate) const fn passkeys(&self) -> Option<&Passkeyed> {
        self.passkeys.as_ref()
    }

    pub(crate) const fn sessions(&self) -> &Sessions {
        &self.sessions
    }

    pub(crate) fn invites(&self) -> &Invites<Arc<CurrentKv>> {
        &self.invites
    }

    /// Whether whoever holds `held` holds `role`, or one that includes it.
    pub(crate) fn holds(&self, held: &[Role], role: &Role) -> bool {
        held.iter().any(|held| self.workflow.holds(held, role))
    }

    /// Whether `person` runs every language `given` holds a role in: an admin
    /// whom `reef.toml` names. Nobody who was invited runs an invite, or one who
    /// was let in for a day would let in others for a year.
    pub(crate) fn governs(&self, person: &Person, given: &Person) -> bool {
        let admin = Role::new(Role::ADMIN);
        let everywhere = self.holds(&person.roles.everywhere, &admin);
        let somewhere = given.roles.everywhere.is_empty() && !given.roles.locales.is_empty();
        let mut locales = given.roles.locales.keys();
        let theirs =
            somewhere && locales.all(|locale| self.holds(&person.roles.of(locale), &admin));
        !is_invited(&person.id) && (everywhere || theirs)
    }

    /// Whether `person` holds every role `given` does, where it does: an admin
    /// gives no role they do not have, which a workflow may keep from them.
    fn gives(&self, person: &Person, given: &Person) -> bool {
        let everywhere = &given.roles.everywhere;
        let all = |held: &[Role], roles: &[Role]| roles.iter().all(|role| self.holds(held, role));
        all(&person.roles.everywhere, everywhere)
            && given
                .roles
                .locales
                .iter()
                .all(|(locale, roles)| all(&person.roles.of(locale), roles))
    }

    /// The subject of `person`, where they may make an invite that lets in
    /// `given`.
    pub(crate) fn maker(&self, person: &Person, given: &Person) -> Option<String> {
        let subject = self.people.subject_of(&person.id)?;
        let may = self.governs(person, given) && self.gives(person, given);
        may.then(|| subject.to_owned())
    }

    /// Whether an invite lets its person in now: in its time, not revoked,
    /// and one its maker could still make. So whoever loses a role, or their
    /// place in `reef.toml`, keeps neither by an invite they made before. One
    /// made by whoever runs the server stands by itself.
    pub(crate) fn stands(&self, kept: &Kept) -> bool {
        let given = kept.invite.person();
        let maker = self.people.signed_in(&kept.maker);
        let theirs = maker.is_some_and(|maker| self.maker(maker, &given).is_some());
        kept.invite.stands(self.now()) && (theirs || kept.maker == HOST_MAKER)
    }

    /// Whether the project is translated into `locale`, spelled as
    /// `reef.toml` spells it.
    pub(crate) fn translates(&self, locale: &Locale) -> bool {
        self.locales.contains(locale)
    }

    /// The languages the project is translated into.
    pub(crate) fn locales(&self) -> &[Locale] {
        &self.locales
    }

    /// The workflow's roles.
    pub(crate) fn roles(&self) -> impl Iterator<Item = &Role> {
        self.workflow.roles.keys()
    }

    /// Whether the workflow has `role`.
    pub(crate) fn has(&self, role: &Role) -> bool {
        self.workflow.roles.contains_key(role)
    }

    /// Whoever `subject` is now: none where `reef.toml` names them no more,
    /// their invite stands no more, or their way in is no longer offered.
    pub(crate) async fn person(&self, subject: &str) -> Result<Option<Person>, RecordError> {
        let (own, way) = people::begun(subject);
        let invited = is_invited(own);
        // Whoever was invited and signs in by a passkey is let in by both.
        let by_invite = !invited || self.offers(SignIn::Invite);
        let by_way = self.offers(way) || (invited && way == SignIn::MagicLink);
        if !(by_invite && by_way) {
            return Ok(None);
        }
        if !invited {
            return Ok(self.people.signed_in(own).cloned());
        }
        let kept = self.invites.get(own).await?;
        let stands = kept.filter(|kept| self.stands(kept));
        Ok(stands.map(|kept| kept.invite.person()))
    }

    /// A sign-in link sent to `address` where somebody signs in by it, and
    /// the same answer where nobody does.
    pub(crate) async fn send(
        &self,
        address: &str,
        peer: Option<Peer>,
    ) -> Result<(), SignInRefusal> {
        let ports = LinkPorts {
            addresses: &self.people,
            kv: &*self.ports.kv,
            crypto: &*self.ports.signer,
            random: &*self.ports.random,
            clock: &*self.ports.clock,
        };
        let client = peer.map(Peer::subject);
        let outbox = &self.ports.outbox;
        self.links
            .ask(&ports, outbox, address, client.as_deref())
            .await
    }

    /// The ports a followed sign-in link is read and spent through.
    fn followed(&self) -> Following<'_> {
        LinkPorts {
            addresses: &self.people,
            kv: &*self.ports.kv,
            crypto: &*self.ports.verifier,
            random: &*self.ports.random,
            clock: &*self.ports.clock,
        }
    }

    /// Whom the sign-in link `followed` carries signs in, with nothing spent.
    pub(crate) async fn check(&self, followed: &Followed) -> Result<Person, SignInRefusal> {
        let ports = self.followed();
        let subject = self.links.check(&ports, &self.sessions, followed).await?;
        self.people
            .signed_in(&subject)
            .cloned()
            .ok_or(unusable(Unusable::Nobody))
    }

    /// A session of whoever the sign-in link `followed` carries signs in, the
    /// link spent.
    pub(crate) async fn open(&self, followed: &Followed) -> Result<Started, SignInRefusal> {
        self.check(followed).await?;
        let ports = self.followed();
        self.links.open(&ports, &self.sessions, followed).await
    }

    /// The id of an invite, drawn at random.
    pub(crate) fn drawn(&self) -> Result<String, SignInRefusal> {
        let token = Token::random(&*self.ports.random).map_err(|_| SignInRefusal::Unrandom)?;
        let digits: String = token.hash().hex().chars().take(DIGITS).collect();
        Ok(format!("{}{digits}", Member::INVITED))
    }

    /// The link of `invite`, which lasts `lasts`.
    ///
    /// Its token is after the `#`, which a browser sends to no server: it is
    /// in no log of a request, and in no `Referer`.
    pub(crate) async fn link(
        &self,
        invite: &Invite,
        lasts: Duration,
    ) -> Result<Secret<String>, SignInRefusal> {
        let Ports {
            signing,
            signer,
            random,
            clock,
            url,
            ..
        } = &self.ports;
        let mint = Mint::new(INVITE_PURPOSE, lasts).subject(&invite.id);
        let minted = signing.mint(&**signer, &**random, &**clock, &mint).await;
        let minted = minted.map_err(|_| SignInRefusal::Setting { what: SIGNING })?;
        let token = minted.token().expose();
        Ok(Secret::new(format!("{url}{INVITED}#{token}")))
    }

    /// The invite `token` is of, where it stands.
    pub(crate) async fn invited(&self, token: &Secret<String>) -> Result<Invite, Shut> {
        self.standing(&self.claimed(token).await?).await
    }

    /// The id of the invite `token` was signed for, whether or not it stands.
    async fn claimed(&self, token: &Secret<String>) -> Result<String, Shut> {
        let expect = Expect::new(INVITE_PURPOSE);
        let (verifier, clock) = (&*self.ports.verifier, &*self.ports.clock);
        let read = self
            .ports
            .keys
            .read(verifier, clock, token.expose(), &expect);
        let claims = read.await.map_err(|error| unread(error.reason()))?;
        let subject = claims.subject().map(str::to_owned);
        Ok(subject.ok_or(unusable(Unusable::Nobody))?)
    }

    /// The invite `id`, where it stands.
    async fn standing(&self, id: &str) -> Result<Invite, Shut> {
        let kept = self.invites.get(id).await?;
        let kept = kept.ok_or(unusable(Unusable::Nobody))?;
        if self.stands(&kept) {
            Ok(kept.invite)
        } else {
            Err(unusable(Unusable::Ended).into())
        }
    }

    /// A session of the person the invite of `token` lets in, in the browser
    /// that sent `headers`.
    pub(crate) async fn enter(
        &self,
        token: &Secret<String>,
        headers: &HeaderMap,
    ) -> Result<Started, Shut> {
        let Ports {
            kv, random, clock, ..
        } = &self.ports;
        let id = self.claimed(token).await?;
        // Read before the invite is judged, so that whatever ends its person's
        // sessions meanwhile ends this one too.
        let proving = self.sessions.proving(&**kv, &id).await?;
        self.standing(&id).await?;
        let proven = proving.held();
        let started = self
            .sessions
            .start(&**kv, &**random, &**clock, headers, &proven);
        Ok(started.await?)
    }

    /// A session of whoever came back from the provider of `door` in the
    /// browser that sent `headers`, and the cookie that takes the sign-in's
    /// name from it.
    ///
    /// They are found by the address the provider says is verified. One with
    /// no such address is turned away as one nobody here has, before anybody
    /// is looked for.
    pub(crate) async fn admit(
        &self,
        door: &Door,
        callback: &Callback,
        headers: &HeaderMap,
    ) -> Result<(Started, SetCookie), Turned> {
        let (address, cleared) = door.vouched(&self.ports, callback).await?;
        let subject = self.people.vouched(&address, door.way());
        let subject = subject.ok_or(Turned::Unnamed)?;
        let Ports {
            kv, random, clock, ..
        } = &self.ports;
        let proven = self.sessions.proving(&**kv, &subject).await?.held();
        let started = self
            .sessions
            .start(&**kv, &**random, &**clock, headers, &proven);
        Ok((started.await?, cleared))
    }

    /// `session` ended, and with `everywhere` every other of whoever it is,
    /// whichever way each was begun:
    /// the cookie that takes it from the browser.
    pub(crate) async fn leave(
        &self,
        session: &Session,
        everywhere: bool,
    ) -> Result<SetCookie, SignInRefusal> {
        let kv = &*self.ports.kv;
        if everywhere {
            let clock = &*self.ports.clock;
            for subject in people::every(session.subject()) {
                self.sessions.end_all(kv, clock, &subject).await?;
            }
        }
        self.sessions.end(kv, session).await
    }
}

/// Below what the sign-in keeps its records in the store.
fn prefix(space: &Space) -> String {
    format!("reef/{}/auth", space.project())
}

/// When what is past its time is removed from the store: each hour.
const HOURLY: &str = "7 * * * *";

/// How many records are looked at in one read of the store.
const PAGE: usize = 200;

/// `url` as an origin, which a page's path is written after: a `/` it ends
/// with left out, and one with a path of its own refused.
fn origin(mut url: String) -> Result<String, SignInRefusal> {
    if url.ends_with('/') {
        url.pop();
    }
    let host = url.split_once("://").map_or(url.as_str(), |(_, host)| host);
    if host.contains(['/', '?', '#', '@']) {
        return Err(SignInRefusal::Setting { what: ORIGIN });
    }
    Ok(url)
}

/// What setting the refusal of a url that is no origin names.
const ORIGIN: &str = "editor's url";

/// The hours of a day.
const HOURS: u64 = 24;

/// `count` days.
pub(crate) fn days(count: u16) -> Duration {
    Duration::from_hours(u64::from(count).saturating_mul(HOURS))
}

/// The ports a followed link is read through.
type Following<'g> =
    LinkPorts<'g, People, CurrentKv, dyn DynVerifier + Send, dyn Random + Send, dyn Clock + Send>;

/// What setting the refusal of an invite that could not be signed names.
const SIGNING: &str = "invite's signing";

/// What setting the refusal of keys that read no invite names.
const KEYS: &str = "invite's keys";

/// Why an invite's link lets nobody in.
#[derive(Debug)]
pub(crate) enum Shut {
    /// It can no longer be used, or could not be checked.
    Refused(SignInRefusal),
    /// The store did not answer, or what it holds does not read.
    Unkept(RecordError),
}

impl From<SignInRefusal> for Shut {
    fn from(refusal: SignInRefusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<RecordError> for Shut {
    fn from(error: RecordError) -> Self {
        Self::Unkept(error)
    }
}

/// The refusal of a link that can no longer be used: whoever followed it is
/// told the same whatever `reason` says to the log.
const fn unusable(reason: Unusable) -> SignInRefusal {
    SignInRefusal::Link { reason }
}

/// An invite's token that was not taken, as a refusal: the link's own, or
/// the host's where its keys could not check one.
const fn unread(reason: Kind) -> SignInRefusal {
    if reason.refused() {
        unusable(Unusable::Refused(reason))
    } else {
        SignInRefusal::Setting { what: KEYS }
    }
}

/// What puts whoever signed in beside each request: the gate, for the routes
/// here, and the person, where the session is of one.
///
/// It refuses nobody, and reads the session, which is found for every request
/// it is asked of. A store that does not answer lets in nobody: `GET /auth/me`
/// says so where another route says only that nobody is signed in.
struct Admitting(Arc<Gate>);

impl Before for Admitting {
    async fn before(&self, request: &mut Parts) -> Result<(), Answered> {
        request.extensions.insert(Arc::clone(&self.0));
        if let Ok(session) = Session::admitted(&request.extensions)
            && let Ok(Some(person)) = self.0.person(session.subject()).await
        {
            request.extensions.insert(person);
        }
        if let Ok(key) = <AccessKey>::admitted(&request.extensions)
            && let Ok(Some(person)) = self.0.person(key.subject()).await
        {
            request.extensions.insert(Holder(person));
        }
        Ok(())
    }

    fn wiring(&self) -> Wiring {
        <Session as Extract<()>>::wiring()
    }
}

/// What a route takes that reads what [`Gate::guard`] puts beside a request.
pub(crate) fn guarded() -> Wiring {
    Wiring::of(Need::middleware::<Admitting>(
        "the sign-in",
        "`Gate::guard`",
    ))
}

#[cfg(test)]
mod tests;
