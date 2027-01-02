//! Reef's HTTP API: what the editor asks of a project, one set of handlers
//! that every host serves, written against ports.
//!
//! - [`app`] is the application: the queue of each language, a message with
//!   where it stands and what the checks say of it, a person's translation
//!   saved and held to the checks first, a move held to the roles they hold,
//!   the moves of many messages at once, and the conflicts the records hold.
//! - [`Server`] is what the handlers read: the project's settings and the
//!   ports a host hands over: its files, the same as a whole ([`Checkout`]),
//!   its clock, and the queue a push's run is sent to.
//!   A project is read and edited through one seam, whether its truth is its
//!   files or the store.
//! - [`Asker`] is who asks, as the host's middleware put them beside it:
//!   [`Local`] puts `reef edit`'s one person there, an admin of every
//!   language, and the editor's sign-in (`reef-auth`) puts whoever signed in.
//! - [`local`] is `reef edit`'s guard: a request whose `Host` or `Origin`
//!   names anything but the loopback port it listens on is refused, against
//!   a page that rebinds a name of its own to it, and every handler that
//!   changes anything refuses a request from another site.
//! - [`message`] is one message as whoever translates it is shown it, and
//!   what the checks say of a translation before it is saved.
//! - [`assist`] is what helps a person beside a message: the glossary's
//!   terms in it, the memory's matches and where the code uses it, an
//!   engine's suggestion held to the checks and written nowhere, and many
//!   messages translated again by a job the request queues.
//! - [`picture`] is the picture of a text in the running app, where
//!   `reef screenshots` took one.
//! - [`settle`] is a conflict settled by a reviewer: where a translation
//!   stands, or, in `hybrid` truth, a message the files and the store each
//!   changed.
//! - [`notes`] is what people said of each message and what was done to
//!   it: its comments and its history, kept in the store.
//! - [`Names`] is what people are called: an answer that says who did
//!   something says their name beside their id, where a host knows one.
//! - [`pages`] is the editor itself: the files of its app, which a host hands
//!   over, answered to anybody, as signing in is one of its pages.
//! - [`hook`] takes a forge's push, checked before its handler runs, and
//!   sends the run it asks for to a queue, so that no request runs it.
//!
//! Every answer that is not what was asked for is a problem document
//! ([`problem`]), but an edit's: what came of an edit is the answer, as
//! [`api::Outcome`] says, with the problems the checks found.

#![forbid(unsafe_code)]

pub mod api;
pub mod assist;
mod checkout;
pub mod contest;
pub mod hook;
pub mod message;
pub mod names;
pub mod notes;
pub mod pages;
mod person;
pub mod picture;
pub mod problem;
mod queues;
mod server;
pub mod settle;
pub mod tally;
#[cfg(test)]
mod testing;
mod truth;

pub use api::app;
pub use checkout::{Checkout, DynCheckout, Unlisted};
pub use names::Names;
pub use person::{Asker, Local, local, loopback};
pub use queues::{Queues, queues};
pub use server::{Server, Store, Writing};
