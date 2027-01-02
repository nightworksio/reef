//! The people `[editor.people]` names, by what signs them in.

use std::collections::BTreeMap;

use lunarlight_signin::{Addresses, Unkept};
use lunarlight_token::Hash;
use reef_config::{Member, SignIn};
use reef_workflow::{Person, Roles};

/// The hex digits of an address's hash a subject holds: enough that no two
/// addresses share them, and a subject stays within what a token carries.
const DIGITS: usize = 32;

/// The people of `reef.toml`, each found by the address they sign in by and
/// by the subject of their sessions.
#[derive(Debug, Default)]
pub(crate) struct People {
    addresses: BTreeMap<String, String>,
    subjects: BTreeMap<String, Person>,
}

impl People {
    pub(crate) fn of(named: &BTreeMap<String, Member>) -> Self {
        let mut people = Self::default();
        for (id, member) in named {
            let subject = subject(id, &member.email);
            let person = Person {
                id: id.clone(),
                roles: Roles {
                    everywhere: member.roles.clone(),
                    locales: member.locales.clone(),
                },
            };
            people
                .addresses
                .insert(member.email.clone(), subject.clone());
            people.subjects.insert(subject, person);
        }
        people
    }

    /// The subject of the sessions of the person `id`, where `reef.toml` names
    /// one.
    pub(crate) fn subject_of(&self, id: &str) -> Option<&str> {
        let mut subjects = self.subjects.iter();
        let found = subjects.find(|(_, person)| person.id == id);
        found.map(|(subject, _)| subject.as_str())
    }

    /// Whoever `subject` is, where `reef.toml` still names them.
    pub(crate) fn signed_in(&self, subject: &str) -> Option<&Person> {
        self.subjects.get(subject)
    }

    /// The subject of the sessions begun at the provider of `way` by whoever
    /// `address` is of, which the provider says is theirs.
    ///
    /// Letters of ASCII alone are taken in either case. Lowering any other
    /// may make one of them, and so one address another's.
    pub(crate) fn vouched(&self, address: &str, way: SignIn) -> Option<String> {
        let subject = self.addresses.get(&address.to_ascii_lowercase())?;
        Some(begun_at(subject, way))
    }
}

/// The ways whose sessions have a subject that names them: each provider's, and
/// a passkey's.
const MARKED: [SignIn; 5] = [
    SignIn::Github,
    SignIn::Gitlab,
    SignIn::Forgejo,
    SignIn::Oidc,
    SignIn::Passkey,
];

/// The subject of the sessions of whoever `subject` is that were begun by
/// `way`, a provider's or a passkey's: their own, with the way after it. So the sessions of a
/// way that is no longer offered are told from the rest.
pub(crate) fn begun_at(subject: &str, way: SignIn) -> String {
    format!("{subject}.{}", way.name())
}

/// Whose sessions `subject` is of, and the way they were begun by.
pub(crate) fn begun(subject: &str) -> (&str, SignIn) {
    let at = |way: SignIn| {
        let before = subject.strip_suffix(way.name())?.strip_suffix('.')?;
        Some((before, way))
    };
    let provided = MARKED.into_iter().find_map(at);
    provided.unwrap_or((subject, SignIn::MagicLink))
}

/// Every subject the sessions of whoever `subject` is may be of, whichever way
/// each was begun.
pub(crate) fn every(subject: &str) -> Vec<String> {
    let (own, _) = begun(subject);
    let provided = MARKED.map(|way| begun_at(own, way));
    [own.to_owned()].into_iter().chain(provided).collect()
}

/// The subject of the sessions of the person `id`, who signs in by `email`.
///
/// It holds the address too, hashed, so that an id given to somebody else
/// later does not hand them, or their roles to, whoever had it before: the
/// sessions and links of the first name nobody from then on. The mark
/// between the two is in no id, so it is no invite's either.
fn subject(id: &str, email: &str) -> String {
    let hash = Hash::of(email).hex();
    let digits: String = hash.chars().take(DIGITS).collect();
    format!("{id}.{digits}")
}

/// An address is handed over trimmed and in lower case, as `reef.toml`'s are
/// read.
impl Addresses for People {
    fn subject(
        &self,
        address: &str,
    ) -> impl Future<Output = Result<Option<String>, Unkept>> + Send {
        std::future::ready(Ok(self.addresses.get(address).cloned()))
    }
}
