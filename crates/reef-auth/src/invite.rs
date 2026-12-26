//! A person let in by a link: who they are, the roles they hold, and until
//! when.
//!
//! The link carries a token signed for this purpose alone, which names the
//! invite. The invite is kept in the store, so that an admin sees whom the
//! project let in and may revoke any of them.

use std::collections::BTreeMap;

use jiff::Timestamp;
use lunarlight_store::{Change, Kv, Record, RecordError, Records, Unfit};
use reef_config::Member;
use reef_model::{Locale, Role};
use reef_store::{Kind, Space};
use reef_workflow::{Person, Roles};
use serde::{Deserialize, Serialize};

/// The purpose an invite's token is made for, which no other token shares.
pub const INVITE_PURPOSE: &str = "reef-invite";

/// The most days an invite stands: past a year, whoever is still there is
/// invited again, or named in `reef.toml`.
pub const MOST_DAYS: u16 = 365;

/// An invite, as the store keeps it and an admin sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invite {
    /// The id its person is known by, wherever Reef records what they did.
    pub id: String,
    /// Who it is for, as its maker calls them.
    pub name: String,
    /// The roles they hold in every language.
    pub roles: Vec<String>,
    /// The roles they hold in one language besides, by its tag.
    pub locales: BTreeMap<String, Vec<String>>,
    /// The id of who made it.
    pub by: String,
    /// When it was made.
    pub at: Timestamp,
    /// When its time is up.
    pub until: Timestamp,
    /// When it was revoked, where it was.
    pub revoked: Option<Timestamp>,
}

impl Invite {
    /// Whether it lets its person in at `now`.
    #[must_use]
    pub fn stands(&self, now: Timestamp) -> bool {
        self.revoked.is_none() && now < self.until
    }

    /// Whom it lets in. A language whose tag does not read is one the
    /// project has no more, and gives no role.
    #[must_use]
    pub fn person(&self) -> Person {
        let read = |(tag, roles): (&String, &Vec<String>)| {
            let locale: Locale = tag.parse().ok()?;
            Some((locale, named(roles)))
        };
        Person {
            id: self.id.clone(),
            roles: Roles {
                everywhere: named(&self.roles),
                locales: self.locales.iter().filter_map(read).collect(),
            },
        }
    }
}

/// The roles of `names`.
pub(crate) fn named(names: &[String]) -> Vec<Role> {
    names.iter().map(Role::new).collect()
}

/// Whether `id` is one an invite gives.
pub(crate) fn is_invited(id: &str) -> bool {
    id.starts_with(Member::INVITED)
}

impl Record for Invite {
    fn to_bytes(&self) -> Result<Vec<u8>, Unfit> {
        serde_json::to_vec(self).map_err(Unfit::new)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Unfit> {
        serde_json::from_slice(bytes).map_err(Unfit::new)
    }
}

/// The invites of one project, in a store.
#[derive(Debug)]
pub(crate) struct Invites<K> {
    records: Records<K>,
    space: Space,
}

impl<K: Kv> Invites<K> {
    pub(crate) const fn new(kv: K, space: Space) -> Self {
        Self {
            records: Records::new(kv),
            space,
        }
    }

    fn at(&self, id: &str) -> Vec<String> {
        let mut at = self.space.all(Kind::Invite);
        at.push(id.to_owned());
        at
    }

    /// Keeps `invite`, whose id was just drawn; whether it was the first.
    pub(crate) async fn add(&self, invite: &Invite) -> Result<bool, RecordError> {
        self.records.add(&self.at(&invite.id), invite).await
    }

    pub(crate) async fn get(&self, id: &str) -> Result<Option<Invite>, RecordError> {
        self.records.get(&self.at(id)).await
    }

    /// Every invite that reads, the latest first.
    pub(crate) async fn all(&self) -> Result<Vec<Invite>, RecordError> {
        let listed = self.records.all(&self.space.all(Kind::Invite)).await?;
        let mut invites: Vec<Invite> = listed.records.into_iter().map(|(_, one)| one).collect();
        invites.sort_by(|one, other| (other.at, &other.id).cmp(&(one.at, &one.id)));
        Ok(invites)
    }

    /// The invite `id` revoked at `now`: as it is then, or none where there
    /// is no such invite. One revoked before keeps when it was.
    pub(crate) async fn revoke(
        &self,
        id: &str,
        now: Timestamp,
    ) -> Result<Option<Invite>, RecordError> {
        let mut then = None;
        let step = |held: Option<Invite>| {
            let Some(mut invite) = held else {
                then = None;
                return Change::Leave;
            };
            let first = invite.revoked.is_none();
            invite.revoked.get_or_insert(now);
            then = Some(invite.clone());
            if first {
                Change::Keep(invite)
            } else {
                Change::Leave
            }
        };
        self.records.update(&self.at(id), step).await?;
        Ok(then)
    }
}
