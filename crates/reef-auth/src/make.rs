//! An invite made: by an admin through the editor, or by whoever runs the
//! server, who needs no session to.

use std::collections::BTreeMap;
use std::time::Duration;

use lunarlight_problem::Problem;
use lunarlight_secret::Secret;
use lunarlight_signin::SignInRefusal;
use reef_config::SignIn;
use reef_model::{Locale, Role};
use reef_workflow::{Person, Roles};
use serde::{Deserialize, Serialize};

use crate::gate::{self, Gate};
use crate::invite::{Invite, Kept, MOST_DAYS, named};
use crate::problem::{self, Refused};

/// The most characters of an invite's name.
const MOST_NAME: usize = 100;

/// Who made an invite that whoever runs the server made, in its `by`.
const HOST: &str = "host";

/// The same as the maker the store keeps. It is no person's subject: each has
/// an id of letters, digits and `-` before a `.`.
pub(crate) const HOST_MAKER: &str = "@host";

/// The invite somebody asks for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wanted {
    /// Who it is for.
    pub name: String,
    /// The roles it gives in every language.
    #[serde(default)]
    pub roles: Vec<String>,
    /// The roles it gives in one language besides, by its tag.
    #[serde(default)]
    pub locales: BTreeMap<String, Vec<String>>,
    /// The days it stands.
    #[serde(default = "month")]
    pub days: u16,
}

impl Wanted {
    /// The days an invite stands unless its maker says.
    pub const DAYS: u16 = 30;
}

const fn month() -> u16 {
    Wanted::DAYS
}

/// What somebody may give by an invite, for the page they make one on: the
/// server decides again as one is made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gives {
    /// The roles in every language.
    pub roles: Vec<String>,
    /// The roles in one language, by its tag: each language they may invite
    /// somebody to.
    pub locales: BTreeMap<String, Vec<String>>,
    /// The days an invite stands unless its maker says.
    pub days: u16,
    /// The most days one may.
    pub most: u16,
}

/// Who makes an invite.
#[derive(Debug)]
pub(crate) enum Maker {
    /// Somebody signed in, held to what they run.
    Person(Person),
    /// Whoever runs the server, who could name anybody in `reef.toml`.
    Host,
}

impl Maker {
    /// Its id, as an invite names who made it.
    fn id(&self) -> &str {
        match self {
            Self::Person(person) => &person.id,
            Self::Host => HOST,
        }
    }
}

/// The invite `wanted`, made by `maker` and kept, with its link.
///
/// # Errors
///
/// One that is none, or that is not `maker`'s to make; and where the store
/// did not keep it, or its link could not be signed.
pub(crate) async fn invite(
    gate: &Gate,
    wanted: Wanted,
    maker: &Maker,
) -> Result<(Invite, Secret<String>), Refused> {
    offered(gate, SignIn::Invite)?;
    let (name, lasts) = checked(gate, &wanted)?;
    let at = gate.now();
    let invite = Invite {
        id: gate.drawn()?,
        name,
        roles: wanted.roles,
        locales: wanted.locales,
        by: maker.id().to_owned(),
        at,
        until: at.checked_add(lasts).map_err(|_| unlasting())?,
        revoked: None,
    };
    let maker = match maker {
        Maker::Person(person) => gate.maker(person, &invite.person()),
        Maker::Host => Some(HOST_MAKER.to_owned()),
    };
    let maker = maker.ok_or_else(problem::ungoverned)?;
    let link = gate.link(&invite, lasts).await?;
    let kept = Kept { maker, invite };
    if !gate.invites().add(&kept).await? {
        return Err(SignInRefusal::Unrandom.into());
    }
    Ok((kept.invite, link))
}

/// That the project offers `way`.
pub(crate) fn offered(gate: &Gate, way: SignIn) -> Result<(), Problem> {
    if gate.offers(way) {
        Ok(())
    } else {
        Err(problem::unoffered(way.name()))
    }
}

impl Gate {
    /// What `person` may give by an invite, where the project offers invites
    /// and one of theirs would be made: by the same rules that make it.
    pub(crate) fn gives_by_invite(&self, person: &Person) -> Option<Gives> {
        let roles = |locale: Option<&Locale>| -> Vec<String> {
            let mut given = Vec::new();
            for role in self.roles() {
                let roles = match locale {
                    None => Roles {
                        everywhere: vec![role.clone()],
                        ..Roles::default()
                    },
                    Some(locale) => Roles {
                        locales: [(locale.clone(), vec![role.clone()])].into(),
                        ..Roles::default()
                    },
                };
                let id = String::new();
                if self.maker(person, &Person { id, roles }).is_some() {
                    given.push(role.to_string());
                }
            }
            given
        };
        let locales = self.locales().iter();
        let locales = locales.map(|locale| (locale.to_string(), roles(Some(locale))));
        let gives = Gives {
            roles: roles(None),
            locales: locales.filter(|(_, roles)| !roles.is_empty()).collect(),
            days: Wanted::DAYS,
            most: MOST_DAYS,
        };
        let any = !(gives.roles.is_empty() && gives.locales.is_empty());
        (any && self.offers(SignIn::Invite)).then_some(gives)
    }
}

/// What whoever runs the server does with invites, from its command line.
impl Gate {
    /// The invite `wanted`, and its link, which is shown this once.
    ///
    /// # Errors
    ///
    /// As `POST /api/invites` refuses one, but for who asks.
    pub async fn host_invites(&self, wanted: Wanted) -> Result<(Invite, Secret<String>), Refused> {
        invite(self, wanted, &Maker::Host).await
    }

    /// Every invite, the latest first, each with whether it lets its person
    /// in now.
    ///
    /// # Errors
    ///
    /// Where the store did not answer.
    pub async fn host_lists(&self) -> Result<Vec<(Invite, bool)>, Refused> {
        let kept = self.invites().all().await?;
        let listed = kept.into_iter().map(|kept| {
            let stands = self.stands(&kept);
            (kept.invite, stands)
        });
        Ok(listed.collect())
    }

    /// The invite `id` revoked: as it is then.
    ///
    /// # Errors
    ///
    /// Where there is none, or the store did not answer.
    pub async fn host_revokes(&self, id: &str) -> Result<Invite, Refused> {
        let revoked = self.invites().revoke(id, self.now()).await?;
        Ok(revoked.ok_or_else(problem::unknown)?.invite)
    }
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
