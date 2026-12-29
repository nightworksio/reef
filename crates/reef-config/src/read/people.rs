//! `[editor]`: who may sign in to a deployed editor, and for how long.

use std::collections::BTreeMap;

use reef_model::Role;

use super::Reader;
use crate::config::{Member, PerLocale, SessionDays};
use crate::file;
use crate::sign_in::SignIn;
use crate::workflow::Workflow;

/// The id of the one person of `reef edit`, whom nobody signs in as.
const LOCAL: &str = "local";

/// The most characters of an id, which every record of what they did holds.
const MOST_ID: usize = 64;

/// The most days a session lasts.
const MOST_DAYS: u16 = 365;

impl Reader<'_> {
    /// How long a session lasts, unused and in all.
    pub(super) fn session(&mut self, idle: u16, most: u16) -> SessionDays {
        for (key, days) in [("idle_days", idle), ("session_days", most)] {
            if !(1..=MOST_DAYS).contains(&days) {
                self.wrong(
                    &format!("editor/{key}"),
                    format!("a session does not last {days} days"),
                    format!("write a number from 1 to {MOST_DAYS}"),
                );
            }
        }
        SessionDays { idle, most }
    }

    /// The people of `[editor.people]`, each with an id, an address of their
    /// own and roles the workflow has.
    pub(super) fn people(
        &mut self,
        written: BTreeMap<String, file::Member>,
        auth: &[SignIn],
        workflow: &PerLocale<Workflow>,
    ) -> BTreeMap<String, Member> {
        let roles = &workflow.default.roles;
        let mut people = BTreeMap::new();
        let mut addresses: BTreeMap<String, String> = BTreeMap::new();
        if !written.is_empty() && !auth.iter().any(|way| way.by_address()) {
            self.wrong(
                "editor/people",
                "nobody signs in by an address, so nobody here can sign in",
                "add `\"magic-link\"`, or a provider such as `\"github\"`, to `auth` in \
                 `[editor]`, or remove `people`",
            );
        }
        for (id, member) in written {
            let here = format!("editor/people/{id}");
            self.id(&here, &id);
            let email = member.email.to_lowercase();
            if !is_address(&email) {
                self.wrong(
                    &format!("{here}/email"),
                    format!("`{}` is no email address", member.email),
                    "write one, such as `ada@example.com`",
                );
            } else if let Some(other) = addresses.insert(email.clone(), id.clone()) {
                self.wrong(
                    &format!("{here}/email"),
                    format!("`{}` is the address of `{other}` too", member.email),
                    "give each person an address of their own",
                );
            }
            for (at, role) in member.roles.iter().enumerate() {
                self.role(&format!("{here}/roles/{at}"), role, roles);
            }
            let locales = self.locales(&format!("{here}/locales"), member.locales.into_iter());
            for (locale, held) in &locales {
                for (at, role) in held.iter().enumerate() {
                    self.role(&format!("{here}/locales/{locale}/{at}"), role, roles);
                }
            }
            let roles: Vec<Role> = member.roles;
            people.insert(
                id,
                Member {
                    email,
                    roles,
                    locales,
                },
            );
        }
        people
    }

    /// Adds that `id`, at `path`, is not one a person may have.
    fn id(&mut self, path: &str, id: &str) {
        let simple = |character: char| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        };
        if id.is_empty() || id.len() > MOST_ID || !id.chars().all(simple) {
            self.wrong(
                path,
                format!("`{id}` is no id of a person"),
                format!("write up to {MOST_ID} lower-case letters, digits and `-`, such as `ada`"),
            );
        } else if id == LOCAL || id.starts_with(Member::INVITED) {
            self.wrong(
                path,
                format!("`{id}` is an id Reef gives itself"),
                "write another, such as `ada`",
            );
        }
    }
}

/// Whether `text` is written as an address: a name and a host with `@`
/// between them, and nothing a mail's header would end at.
fn is_address(text: &str) -> bool {
    let parts = text.split_once('@');
    parts.is_some_and(|(name, host)| !name.is_empty() && !host.is_empty() && !host.contains('@'))
        && !text.contains(|character: char| {
            character.is_whitespace() || character.is_control() || "<>,;\"".contains(character)
        })
}
