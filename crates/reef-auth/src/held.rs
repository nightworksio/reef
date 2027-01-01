//! The access keys people make for a coding assistant, which opens the tools
//! of `reef mcp` over HTTP and nothing else.
//!
//! A key is `lunarlight-signin`'s: kept as its hash, ended with every session
//! of its holder and by its own time, and revoked by whoever made it. It says
//! whose it is and what it may do at most. What its holder may do is looked up
//! at each request, as it is of a session, so a role taken away in `reef.toml`
//! holds for their keys from the next one.

use std::cmp::Reverse;
use std::sync::Arc;
use std::time::Duration;

use lunarlight_moth::{Extract, Incoming, Wiring};
use lunarlight_moth_auth::{AccessKey, AuthRefusal, Scopes, Session};
use lunarlight_secret::Secret;
use lunarlight_signin::{
    AccessKeys, Contact, Contacts, KeyFault, KeyPorts, Maker, NewKey, Sessions, SignInRefusal,
    Unkept,
};
use reef_config::{Config, McpTool};
use reef_model::Role;
use reef_workflow::Person;
use serde::{Deserialize, Serialize};

use crate::gate::{Gate, days, guarded};
use crate::people;
use crate::problem::{self, Refused};

/// What every key of Reef's begins with.
const MARK: &str = "reef";

/// How many days a key lasts unless its maker says, and at most.
const DAYS: u16 = 90;
pub(crate) const MOST_DAYS: u16 = 365;

/// Where the host serves the tools, below the editor's origin.
pub const MCP_PATH: &str = "/mcp";

/// What a key may let an assistant do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Use {
    /// Find, show and check texts: what every key may.
    Read,
    /// Add a source text that is not there.
    Add,
    /// Have the project's engines translate, which may cost money.
    Translate,
}

impl Use {
    const ALL: [Self; 3] = [Self::Read, Self::Add, Self::Translate];

    /// The scope a key has for it.
    const fn scope(self) -> &'static str {
        match self {
            Self::Read => "texts:read",
            Self::Add => "texts:add",
            Self::Translate => "texts:translate",
        }
    }
}

/// What a key may be for in the project of `config`: reading, and whatever else
/// one of the tools it serves does. None where no assistant is served.
pub(crate) fn opened(config: &Config) -> Vec<Use> {
    let serves = |tool| config.served_tools().any(|served| served == tool);
    let open = |one: &Use| match one {
        Use::Read => true,
        Use::Add => serves(McpTool::Add),
        Use::Translate => serves(McpTool::Translate),
    };
    let uses = Use::ALL.into_iter().filter(|_| config.mcp.http);
    uses.filter(open).collect()
}

/// What a key somebody makes may be for, for the page they make one on: the
/// server decides again as one is made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Opens {
    /// Where an assistant reaches the tools.
    pub address: String,
    /// What it may do.
    pub uses: Vec<Use>,
    /// The days it lasts unless its maker says.
    pub days: u16,
    /// The most days one may.
    pub most: u16,
}

/// What a key needs for any tool.
struct Reads;

impl Scopes for Reads {
    const SCOPES: &[&str] = &[Use::Read.scope()];
}

/// The keys of a project, ended with `sessions` and kept below `prefix`.
pub(crate) fn keys(sessions: Sessions, prefix: &str) -> Result<AccessKeys, SignInRefusal> {
    Ok(AccessKeys::new(MARK, sessions)?
        .longest(days(MOST_DAYS))
        .prefix(prefix))
}

/// Whoever `person` is by a key, put beside the request that carries it. It is
/// no [`Person`], so that a key signs nobody in to the editor.
#[derive(Clone)]
pub(crate) struct Holder(pub(crate) Person);

/// Who a request's access key is of, and what the key may do: what a route for
/// an assistant takes.
///
/// A request with no key, with one that opens nothing any more, or with one of
/// somebody who may no longer sign in is answered `401`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyed {
    /// Its holder, with the roles they have now.
    pub person: Person,
    /// What the key may do at most.
    pub uses: Vec<Use>,
}

impl<C> Extract<C> for Keyed {
    type Refused = AuthRefusal;

    fn wiring() -> Wiring {
        <AccessKey<Reads> as Extract<C>>::wiring().and(guarded())
    }

    fn extract(incoming: &Incoming, context: &Arc<C>) -> Result<Self, AuthRefusal> {
        let key = <AccessKey<Reads> as Extract<C>>::extract(incoming, context)?;
        let holder = incoming.extensions().get::<Holder>().cloned();
        let Holder(person) = holder.ok_or(SignInRefusal::AccessKey {
            reason: KeyFault::Unknown,
        })?;
        let held = |one: &Use| key.scopes().iter().any(|scope| scope == one.scope());
        Ok(Self {
            person,
            uses: Use::ALL.into_iter().filter(held).collect(),
        })
    }
}

/// A key as it is asked for.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WantedKey {
    /// What its maker calls it.
    name: String,
    /// What it may do beside reading.
    #[serde(default)]
    uses: Vec<Use>,
    /// How many days it lasts.
    #[serde(default = "lasting")]
    days: u16,
}

const fn lasting() -> u16 {
    DAYS
}

/// A key as its holder's list shows it: never the key itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedKey {
    /// What it is revoked by.
    pub id: String,
    /// What its maker calls it.
    pub name: String,
    /// What it may do.
    pub uses: Vec<Use>,
    /// When it was made, when its time is up and when it was last used, to the
    /// hour, each in seconds since 1970.
    pub created: i64,
    /// When its time is up.
    pub expires: i64,
    /// When it was last used, where it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used: Option<i64>,
    /// Whether it opens anything now.
    pub stands: bool,
}

impl ListedKey {
    fn of(key: &lunarlight_signin::AccessKey, stands: bool) -> Self {
        let held = |one: &Use| key.scopes().iter().any(|scope| scope == one.scope());
        Self {
            id: key.id().to_owned(),
            name: key.name().to_owned(),
            uses: Use::ALL.into_iter().filter(held).collect(),
            created: key.created(),
            expires: key.expires(),
            used: key.used(),
            stands,
        }
    }
}

/// A key just made: what is shown this once, and what is listed of it.
pub(crate) type MadeKey = (Secret<String>, ListedKey);

/// Where the holder of a key, or of a passkey, is told of it: nowhere, as the one mail Reef
/// words is a sign-in link's. Their list shows it.
pub(crate) struct Untold;

impl Contacts for Untold {
    fn contact(&self, _: &str) -> impl Future<Output = Result<Option<Contact>, Unkept>> + Send {
        std::future::ready(Ok(None))
    }
}

impl Gate {
    /// What a key of `person` may do at most, as the roles they hold now have
    /// it: whoever translates any language may add a text and have one
    /// translated, as the editor lets them ask the engines.
    fn uses(&self, person: &Person) -> Vec<Use> {
        let translator = Role::new(Role::TRANSLATOR);
        let locales = person.roles.locales.values().flatten();
        let held: Vec<Role> = person
            .roles
            .everywhere
            .iter()
            .chain(locales)
            .cloned()
            .collect();
        let all = self.holds(&held, &translator);
        let uses = Use::ALL.into_iter();
        uses.filter(|one| *one == Use::Read || all).collect()
    }

    /// A key made for whoever is signed in to `session`, as `wanted` says.
    pub(crate) async fn key(
        &self,
        session: &Session,
        wanted: WantedKey,
    ) -> Result<MadeKey, Refused> {
        let person = self.person(session.subject()).await?;
        let person = person.ok_or_else(problem::nobody)?;
        let maker = self.uses(&person).into_iter().map(Use::scope);
        let maker = Maker::signed_in(session, maker);
        let lasts: Duration = days(wanted.days);
        let asked = [Use::Read].into_iter().chain(wanted.uses);
        let asked = asked.fold(NewKey::new(wanted.name.trim(), lasts), |key, one| {
            key.scope(one.scope())
        });
        let ports = KeyPorts {
            contacts: &Untold,
            outbox: &self.ports().outbox,
            kv: &*self.ports().kv,
            random: &*self.ports().random,
            clock: &*self.ports().clock,
        };
        let made = self.keys().make(&ports, &maker, &asked).await;
        let made = made.map_err(|refusal| match refusal {
            SignInRefusal::NotFresh => problem::stale().into(),
            SignInRefusal::Unmade { reason } => problem::keyless(reason).into(),
            other => Refused::from(other),
        })?;
        Ok((made.secret().clone(), ListedKey::of(made.entry(), true)))
    }

    /// What a key of `person` may be for, where assistants are served.
    pub(crate) fn opens(&self, person: &Person) -> Option<Opens> {
        let theirs = self.uses(person);
        let opened = self.opened().iter().copied();
        let uses: Vec<Use> = opened.filter(|one| theirs.contains(one)).collect();
        (!uses.is_empty()).then(|| Opens {
            address: format!("{}{MCP_PATH}", self.ports().url),
            uses,
            days: DAYS,
            most: MOST_DAYS,
        })
    }

    /// The keys of whoever is signed in to `session`, the latest first,
    /// whichever way they were signed in as they made each.
    pub(crate) async fn listed(&self, session: &Session) -> Result<Vec<ListedKey>, Refused> {
        let (kv, clock) = (&*self.ports().kv, &*self.ports().clock);
        let mut listed = Vec::new();
        for subject in people::every(session.subject()) {
            // One made by a way that is no longer offered opens nothing.
            let offered = self.person(&subject).await?.is_some();
            let keys = self.keys().list(kv, clock, &subject).await?;
            let keys = keys.iter();
            listed.extend(keys.map(|one| ListedKey::of(one.key(), one.stands() && offered)));
        }
        listed.sort_by_key(|key| Reverse(key.created));
        Ok(listed)
    }

    /// The key `id` of whoever is signed in to `session` revoked. One that is
    /// somebody else's is answered as one there is not.
    pub(crate) async fn drop_key(&self, session: &Session, id: &str) -> Result<(), Refused> {
        let kv = &*self.ports().kv;
        for subject in people::every(session.subject()) {
            match self.keys().revoke(kv, &subject, id).await {
                Err(SignInRefusal::NotFound { .. }) => {}
                done => return Ok(done?),
            }
        }
        Err(SignInRefusal::NotFound { hidden: None }.into())
    }
}

#[cfg(test)]
mod tests;
