//! The configurable states, transitions, roles and ship rules.
//!
//! `reef-config` reads a workflow from `reef.toml`, with its presets, and
//! refuses one a translation could get stuck in. This crate holds a
//! translation to it: who may move it where ([`Flow::may`]), where an
//! engine's translation lands ([`Flow::propose`]), what a changed source does
//! to it ([`Flow::refresh`]), how a conflict is settled ([`Flow::settle`]), and
//! whether a build may ship it ([`ship`]).
//!
//! Where each translation stands is recorded ([`Standing`]) in a [`Ledger`]:
//! the state sidecars of `files` mode ([`Sidecars`], [`sidecar`]), or the
//! store. [`Reconcile`] puts the record, the catalog and its source together
//! into where each translation stands now. A format that writes states of
//! its own, as PO and XLIFF do, meets the workflow's through a
//! [`StateTable`], and `[state.authority]` says whether the file or the
//! record is believed; [`check`] tells `reef doctor` what a format loses.
//!
//! Nothing here reads a file, the time or the network itself: a caller hands
//! in where each translation stands, a clock and the ports, and keeps what
//! comes back.
//!
//! ```
//! use jiff::Timestamp;
//! use reef_model::{Fingerprint, Role, State};
//! use reef_workflow::{Actor, Flow, Refusal, Standing};
//!
//! let text = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n";
//! let config = reef_config::read("reef.toml", text)?;
//! let flow = Flow::of(&config, &"nl".parse()?);
//! let (source, now) = (fingerprint("Hello"), Timestamp::UNIX_EPOCH);
//!
//! // An engine's translation waits for review, and goes no further.
//! let machine = flow.propose(&Standing::missing(), "deepl", (&source, &fingerprint("Hallo")), now)?;
//! assert_eq!(machine.state, State::new("machine"));
//! let approved = State::new("approved");
//! let engine = Actor::Engine("deepl".into());
//! assert!(flow.may(&machine, &approved, &engine).is_err());
//!
//! // A reviewer reviews it.
//! let ana = Actor::Person { id: "ana".into(), roles: vec![Role::new(Role::REVIEWER)] };
//! let reviewed = flow.advance(&machine, &State::new("reviewed"), &ana, &source, now)?;
//!
//! // Its source changes, and the translation is outdated.
//! let changed = fingerprint("Hello!");
//! assert_eq!(
//!     flow.advance(&reviewed, &approved, &ana, &changed, now),
//!     Err(Refusal::Behind { changed: State::new("outdated") }),
//! );
//! let outdated = flow.refresh(&reviewed, &changed, now).ok_or("unmoved")?;
//! assert_eq!(outdated.state, State::new("outdated"));
//!
//! # fn fingerprint(text: &str) -> Fingerprint {
//! #     use reef_model::{Entry, Key, Message, Syntax};
//! #     let message = Message::new(Syntax::Plain, text);
//! #     let entry = Entry {
//! #         key: Key::new("hello"),
//! #         message,
//! #         description: None,
//! #         state: None,
//! #         references: Vec::new(),
//! #     };
//! #     Fingerprint::of(&entry)
//! # }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![forbid(unsafe_code)]

mod doctor;
mod flow;
mod ledger;
mod person;
mod reads;
mod reconcile;
mod settle;
mod ship;
pub mod sidecar;
mod standing;
mod table;

pub use doctor::{STATES, check};
pub use flow::{Flow, Refusal};
pub use ledger::{
    Change, Kept, Ledger, LedgerError, Rewritten, Sheet, Sidecars, recorded, rerecorded,
};
pub use person::{Person, Roles};
pub use reads::{Ahead, Reads};
pub use reconcile::{Conflict, Found, Reconcile, Reconciled, fingerprints, kept_text};
pub use settle::Choice;
pub use ship::{ID, Shipped, ship};
pub use sidecar::{GITATTRIBUTES, Sidecar, SidecarError};
pub use standing::{Actor, By, Standing};
pub use table::StateTable;
