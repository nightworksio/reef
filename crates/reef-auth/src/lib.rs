//! Signs translators in to a deployed editor, and gives them a role per
//! locale.
//!
//! Sessions, sign-in links and the check that a request is the editor's own
//! are `lunarlight-signin`'s, which `lunarlight-moth-auth` joins to an
//! application. What is here is who may sign in, and as whom:
//!
//! - [`Gate`] is the sign-in of one project: the ways `[editor] auth` offers,
//!   the people `[editor.people]` names and the invites the store keeps.
//! - [`Gate::guard`] mounts it on an application: the [`routes`], and
//!   middleware that puts whoever signed in beside each request, as a
//!   [`Person`](reef_workflow::Person), for `reef-server`'s handlers to read.
//! - [`Invite`] is a person let in by a link: a name, the roles they hold and
//!   until when. Its link signs them in as often as they follow it, until its
//!   time is up or an admin revokes it.
//!
//! - A passkey is added by whoever signed in another way, and signs the same
//!   person in from then on.
//! - [`Gate::reach`] sets up the providers people sign in at: a forge, or an
//!   `OpenID` provider. Whoever comes back from one is found by the address it
//!   says is verified, among those `[editor.people]` names, and by nothing
//!   else.
//!
//! A session says who signed in and nothing of what they may do. That is
//! looked up at each request, so a role taken away in `reef.toml` and an
//! invite revoked hold from the next one.

#![forbid(unsafe_code)]

mod gate;
mod held;
mod invite;
mod links;
mod mail;
mod make;
mod passkey;
mod people;
pub mod problem;
mod provider;
mod reaches;
pub mod routes;
#[cfg(test)]
mod testing;

pub use gate::{Gate, Naming, Ports, Unready};
pub use held::{Keyed, ListedKey, MCP_PATH, Opens, Use, WantedKey};
pub use invite::{INVITE_PURPOSE, Invite, MOST_DAYS};
pub use links::{KEY, KEY_IS, OLD_KEYS, keys, letter};
pub use mail::{outbox, unmailed};
pub use make::{Gives, Wanted};
pub use passkey::{AddedPasskey, ListedPasskey};
pub use problem::Refused;
pub use provider::{Log, Reach};
pub use reaches::reaches;
