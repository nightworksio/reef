//! The passkeys people add, and sign in with from then on.
//!
//! A passkey is `lunarlight-signin`'s to register and to check. It is kept with
//! the person who added it, whom `reef.toml` names or an invite let in, so it
//! opens no more than they do: who they are and what they may do is looked up at
//! each request, as of any session.
//!
//! Somebody has to be signed in to add one, and to have signed in within ten
//! minutes, as whoever took a session would keep the account by a passkey of
//! theirs. So `passkey` is offered beside another way and never alone.
//!
//! A session it began says so, as one of a provider's does. It ends where `auth`
//! offers `passkey` no more, and where its person takes any passkey of theirs
//! away: which of them began it is not known, and one is taken away as it is lost.

use std::sync::Arc;
use std::time::Duration;

use http::HeaderMap;
use jiff::Timestamp;
use lunarlight_crypto::Digest;
use lunarlight_http::SetCookie;
use lunarlight_moth::Peer;
use lunarlight_moth_auth::Session;
use lunarlight_signin::{Asked, PasskeyPorts, Passkeys, SignInRefusal, Started};
use lunarlight_store::{
    Change, CurrentKv, Limit, Limiter, Listed, Rate, Record, RecordError, Records, Unfit,
};
use lunarlight_webauthn::{CredentialRecord, Kind as Why, RelyingParty, User};
use reef_config::SignIn;
use reef_store::{Kind, Space};
use reef_workflow::Person;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::gate::{Gate, Ports};
use crate::held::Untold;
use crate::people;
use crate::problem::{self, Refused};

/// What the browser calls the editor as it asks for a passkey.
const NAME: &str = "Reef";

/// The most passkeys one person has, and the most characters of a name.
const MOST: usize = 20;
const LONGEST: usize = 100;

/// A passkey as the store keeps it: whose it is, what they call it and when it
/// was added and last used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    /// Whom it signs in, as their sessions name them whichever way each was
    /// begun.
    subject: String,
    name: String,
    added: Timestamp,
    used: Option<Timestamp>,
    /// Its record, as `lunarlight-webauthn` writes it.
    record: String,
}

impl Record for Kept {
    fn to_bytes(&self) -> Result<Vec<u8>, Unfit> {
        serde_json::to_vec(self).map_err(Unfit::new)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Unfit> {
        serde_json::from_slice(bytes).map_err(Unfit::new)
    }
}

/// A passkey as its holder's list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedPasskey {
    /// What it is removed by.
    pub id: String,
    /// What its holder calls it.
    pub name: String,
    /// When it was added, and when it last signed them in, each in seconds since
    /// 1970.
    pub added: i64,
    /// When it last signed them in, where it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used: Option<i64>,
    /// Whether it is on other devices of theirs too, as one a password manager
    /// keeps is.
    pub synced: bool,
}

/// The passkey a browser made, and what its holder calls it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddedPasskey {
    name: String,
    /// The browser's answer, as its `toJSON()` writes it.
    response: Box<RawValue>,
}

/// The passkeys of one project.
pub(crate) struct Passkeyed {
    passkeys: Passkeys,
    records: Records<Arc<CurrentKv>>,
    space: Space,
    /// How often one client may have a sign-in begun, and where that is counted.
    clients: Limit,
    counted: Vec<String>,
}

impl Passkeyed {
    /// Those of the editor at the address of `ports`, kept below `prefix` while
    /// they are asked for.
    pub(crate) fn new(ports: &Ports, prefix: &str) -> Result<Self, SignInRefusal> {
        let host = ports.url.split_once("://").map_or("", |(_, host)| host);
        let domain = host.split_once(':').map_or(host, |(domain, _)| domain);
        let party = RelyingParty::builder(domain, NAME).origin(&ports.url);
        let party = party
            .build()
            .map_err(|_| SignInRefusal::Setting { what: PARTY })?;
        Ok(Self {
            passkeys: Passkeys::new(party).prefix(prefix),
            records: Records::new(Arc::clone(&ports.kv)),
            space: ports.space.clone(),
            clients: Limit::new("passkey-clients", Rate::every(EVERY).burst(AT_ONCE)),
            counted: vec![prefix.to_owned(), "limit".to_owned()],
        })
    }

    /// One more sign-in begun by `client` counted, as each one is a record of
    /// the store that anybody may have made: held to what a sign-in at a provider
    /// is. A count that could not be kept lets nothing through.
    async fn admits(&self, ports: &Ports, client: &str) -> Result<(), Refused> {
        let client = Digest::of(format!("client {client}")).hex();
        let limiter = Limiter::new(&*ports.kv, &*ports.clock, self.counted.clone());
        let verdict = limiter
            .admit(&[(&self.clients, client.as_str())], 1)
            .await?;
        if verdict.admitted() {
            Ok(())
        } else {
            let wait = verdict.wait();
            Err(SignInRefusal::Throttled { wait }.into())
        }
    }

    /// Where the passkey is kept that `id` names: the digest of what the browser
    /// calls it, which may be longer than a key of the store.
    fn at(&self, id: &str) -> Vec<String> {
        let mut at = self.space.all(Kind::Passkey);
        at.push(id.to_owned());
        at
    }

    /// The passkeys of `subject`, each by its id, the latest first.
    async fn of(&self, subject: &str) -> Result<Vec<(String, Kept)>, RecordError> {
        let all: Listed<Kept> = self.records.all(&self.space.all(Kind::Passkey)).await?;
        let mut theirs: Vec<(String, Kept)> = all
            .records
            .into_iter()
            .filter(|(_, kept)| kept.subject == subject)
            .filter_map(|(key, kept)| Some((key.last()?.clone(), kept)))
            .collect();
        theirs.sort_by(|a, b| b.1.added.cmp(&a.1.added).then_with(|| a.0.cmp(&b.0)));
        Ok(theirs)
    }
}

/// A client begins so many sign-ins at once, and one more each time after: as
/// many as at a provider.
const AT_ONCE: u32 = 20;
const EVERY: Duration = Duration::from_secs(6);

/// What setting the refusal of an address no passkey can be made for names.
const PARTY: &str = "editor's url, which passkeys are made for";

/// The id of the passkey the browser calls `credential`.
fn id(credential: &[u8]) -> String {
    Digest::of(credential).hex()
}

/// The record `kept` holds, where it reads.
fn record(kept: &Kept) -> Result<CredentialRecord, Refused> {
    let read = CredentialRecord::from_json(kept.record.as_bytes());
    read.map_err(|error| refusal(error.reason()))
}

/// That a passkey signs nobody in: whoever holds it is told the same whatever
/// `reason` says to the log.
fn refusal(reason: Why) -> Refused {
    SignInRefusal::Passkey { reason }.into()
}

/// What a passkey is called by `name`, where it may be.
fn named(name: &str) -> Result<&str, Refused> {
    let name = name.trim();
    let fits = (1..=LONGEST).contains(&name.chars().count());
    if fits && !name.chars().any(char::is_control) {
        Ok(name)
    } else {
        Err(problem::nameless().into())
    }
}

/// What `kept`, whose id is `id`, is listed as.
fn listed(id: String, kept: &Kept) -> ListedPasskey {
    let synced = record(kept).is_ok_and(|record| record.backup_state());
    ListedPasskey {
        id,
        name: kept.name.clone(),
        added: kept.added.as_second(),
        used: kept.used.map(Timestamp::as_second),
        synced,
    }
}

/// What a passkey becomes as it signed somebody in at `now`: its record as it is
/// `fresh`, where it still is what it `was` as the answer was checked. One that
/// signed in once more meanwhile keeps what that left, or its counter would go
/// back, and one taken away stays away.
fn used(kept: Option<Kept>, was: &str, fresh: &str, now: Timestamp) -> Change<Kept> {
    match kept {
        Some(kept) if kept.record == was => Change::Keep(Kept {
            record: fresh.to_owned(),
            used: Some(now),
            ..kept
        }),
        _ => Change::Leave,
    }
}

impl Gate {
    fn offering(&self) -> Result<&Passkeyed, Refused> {
        let unoffered = || problem::unoffered(SignIn::Passkey.name()).into();
        self.passkeys().ok_or_else(unoffered)
    }

    /// Whoever is signed in to `session`, and how their passkeys name them.
    async fn holder(&self, session: &Session) -> Result<(Person, String), Refused> {
        let person = self.person(session.subject()).await?;
        let person = person.ok_or_else(problem::nobody)?;
        let (own, _) = people::begun(session.subject());
        Ok((person, own.to_owned()))
    }

    /// A sign-in by any passkey of the editor's begun from `peer`.
    pub(crate) async fn challenged(&self, peer: Option<Peer>) -> Result<Asked, Refused> {
        let Ports {
            kv, random, clock, ..
        } = self.ports();
        let offered = self.offering()?;
        if let Some(client) = peer.map(Peer::subject) {
            offered.admits(self.ports(), &client).await?;
        }
        let begun = offered
            .passkeys
            .begin_authentication(&**kv, &**random, &**clock, &[]);
        Ok(begun.await?)
    }

    /// A session of whoever the passkey is of that the browser, which sent
    /// `headers`, answered `response` with, and the cookie that takes the
    /// sign-in's name from it.
    pub(crate) async fn opened_by_passkey(
        &self,
        headers: &HeaderMap,
        response: &[u8],
    ) -> Result<(Started, SetCookie), Refused> {
        let Ports {
            kv,
            random,
            clock,
            verifier,
            ..
        } = self.ports();
        let offered = self.offering()?;
        let answer = Passkeys::answer(response)?;
        let at = offered.at(&id(answer.id()));
        let unknown = || refusal(Why::Id);
        let held: Kept = offered.records.get(&at).await?.ok_or_else(unknown)?;
        let subject = people::begun_at(&held.subject, SignIn::Passkey);
        // Read before the passkey is, so that one taken away meanwhile, which
        // ends what it began, ends this too.
        let proving = self.sessions().proving(&**kv, &subject).await?;
        let held: Kept = offered.records.get(&at).await?.ok_or_else(unknown)?;
        let signed = offered
            .passkeys
            .finish_authentication(
                &**kv,
                &**verifier,
                &**clock,
                headers,
                &answer,
                (proving, &record(&held)?),
            )
            .await?;
        // One whose person may sign in no more is turned away here, and not at
        // their next request.
        let person = self.person(&subject).await?;
        person.ok_or_else(problem::nobody)?;
        let (proven, cleared) = (signed.proven().clone(), signed.cleared().clone());
        let (now, fresh) = (clock.now(), signed.into_record().to_json());
        let step = |kept| used(kept, &held.record, &fresh, now);
        offered.records.update(&at, step).await?;
        let sessions = self.sessions();
        let started = sessions.start(&**kv, &**random, &**clock, headers, &proven);
        Ok((started.await?, cleared))
    }

    /// The passkeys of whoever is signed in to `session`, the latest first.
    pub(crate) async fn passkeys_of(
        &self,
        session: &Session,
    ) -> Result<Vec<ListedPasskey>, Refused> {
        let (_, own) = self.holder(session).await?;
        let theirs = self.offering()?.of(&own).await?;
        let theirs = theirs.into_iter();
        Ok(theirs.map(|(id, kept)| listed(id, &kept)).collect())
    }

    /// A passkey begun for whoever is signed in to `session`, on nothing that
    /// holds one of theirs already. What it is to be called is judged here, as a
    /// browser has made one by the time it is kept.
    pub(crate) async fn adding(&self, session: &Session, name: &str) -> Result<Asked, Refused> {
        let offered = self.offering()?;
        named(name)?;
        let (person, own) = self.holder(session).await?;
        let theirs = offered.of(&own).await?;
        if theirs.len() >= MOST {
            return Err(problem::too_many().into());
        }
        let records = theirs.iter().filter_map(|(_, kept)| record(kept).ok());
        let records: Vec<CredentialRecord> = records.collect();
        // What the browser shows them by, and the handle that says nothing of
        // who they are.
        let mut names = self.names()([person.id.clone()].into()).await;
        let called = names.remove(&person.id).unwrap_or(person.id);
        let handle = Digest::of(format!("reef-passkey/{own}")).hex();
        let user = User::new(handle.as_bytes(), &called, &called);
        let Ports {
            kv, random, clock, ..
        } = self.ports();
        let begun = offered
            .passkeys
            .begin_adding(&**kv, &**random, &**clock, session, &user, &records);
        begun.await.map_err(stale)
    }

    /// The passkey the browser, which sent `headers`, made for whoever is signed
    /// in to `session`, kept, and the cookie that takes the name of its making
    /// from it.
    pub(crate) async fn added(
        &self,
        session: &Session,
        headers: &HeaderMap,
        added: &AddedPasskey,
    ) -> Result<(ListedPasskey, SetCookie), Refused> {
        let offered = self.offering()?;
        let name = named(&added.name)?;
        let (_, own) = self.holder(session).await?;
        let ports = self.ports();
        let registering = PasskeyPorts {
            contacts: &Untold,
            outbox: &ports.outbox,
            kv: &*ports.kv,
            verifier: &*ports.verifier,
            clock: &*ports.clock,
        };
        let response = added.response.get().as_bytes();
        let registered = offered
            .passkeys
            .finish_adding(&registering, self.sessions(), headers, session, response)
            .await
            .map_err(stale)?;
        let cleared = registered.cleared().clone();
        let record = registered.into_record();
        let id = id(record.id());
        let kept = Kept {
            subject: own,
            name: name.to_owned(),
            added: self.now(),
            used: None,
            record: record.to_json(),
        };
        // Counted again where it is kept, as several may have been begun at once.
        if offered.of(&kept.subject).await?.len() >= MOST {
            return Err(problem::too_many().into());
        }
        // One that is there already is somebody's, and stays theirs.
        if !offered.records.add(&offered.at(&id), &kept).await? {
            return Err(refusal(Why::Id));
        }
        Ok((listed(id, &kept), cleared))
    }

    /// The passkey `id` of whoever is signed in to `session` taken away, and
    /// every session a passkey of theirs began ended, with the access keys made in
    /// it. One that is somebody
    /// else's is answered as one there is not.
    ///
    /// The sessions are ended before it is taken away, so that whoever asks again
    /// after a store that failed halfway still finds it, and once more after, for
    /// a sign-in that came between.
    pub(crate) async fn remove_passkey(&self, session: &Session, id: &str) -> Result<(), Refused> {
        let offered = self.offering()?;
        let (_, own) = self.holder(session).await?;
        let at = offered.at(id);
        let held: Option<Kept> = offered.records.get(&at).await?;
        if held.is_none_or(|kept| kept.subject != own) {
            return Err(problem::unknown_passkey().into());
        }
        let Ports { kv, clock, .. } = self.ports();
        let begun = people::begun_at(&own, SignIn::Passkey);
        let sessions = self.sessions();
        sessions.end_all(&**kv, &**clock, &begun).await?;
        let taken = |_: Option<Kept>| Change::Remove;
        offered.records.update(&at, taken).await?;
        sessions.end_all(&**kv, &**clock, &begun).await?;
        Ok(())
    }
}

/// `refusal`, with one of a sign-in too long ago in words of the editor's.
fn stale(refusal: SignInRefusal) -> Refused {
    match refusal {
        SignInRefusal::NotFresh => problem::stale().into(),
        other => other.into(),
    }
}

#[cfg(test)]
mod tests;
