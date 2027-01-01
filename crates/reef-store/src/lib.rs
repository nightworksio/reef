//! Keeps catalogs and the stored state in step.
//!
//! The serverless and container layers keep their state in a store, a
//! `lunarlight-store` [`Kv`](lunarlight_store::Kv): D1 or a Durable Object on
//! Workers, SQLite or Postgres in the container. Every write is conditional on
//! what was read, so nobody's change is overwritten unseen. What is here:
//!
//! - [`StoreLedger`], the record of where each translation stands, kept in
//!   the store: the [`Ledger`](reef_workflow::Ledger) of `store` truth, with
//!   one record for each sheet, so a write is one conditional write.
//! - [`Sheets`], the messages themselves in `store` truth, a [`Stored`] for
//!   each sheet, each message [`Held`] whole.
//! - [`Queue`], the conflict queue: what only someone can decide, kept until
//!   they do, and settled once what they chose is written.
//! - [`Notes`], what people said of each message and what was done to it:
//!   its comments and its history, in every truth mode.
//! - [`Mode`], what each truth mode reads and writes, and [`Truthful`], the
//!   ledger it keeps.
//! - [`Hybrid`], `hybrid` truth: the files and the store brought together
//!   by a three-way merge of each message ([`merge`]), with what someone chose
//!   for a conflict.
//! - [`View`], the store's messages as the files they would be exported to,
//!   which whatever reads and edits a project's files reads and edits instead
//!   of them: how `store` and `hybrid` truth are served.
//! - [`import`], a project's files put into the store of `store` truth.
//! - [`export()`], the store's messages written into a catalog's file,
//!   [`Exports`], those of every catalog of a project, and [`publish()`], what was exported committed through a forge's API, straight
//!   onto a branch or with a pull request.
//! - [`catalogs()`], the files of a project's catalogs, each with the sheet
//!   it holds.
//! - [`check`], what `reef doctor` says of the truth, the layer and the
//!   backend together.
//!
//! Everything is under one project's [`Space`], so one store serves several
//! projects. A store that holds only small values, as a Durable Object does,
//! is wrapped in `lunarlight_store::Pieced`, which is a `Kv` itself.
//!
//! Nothing here reaches a runtime, the network or a file itself: a caller
//! hands in the store, the files and an HTTP client that sends through
//! `lunarlight-egress`.

#![forbid(unsafe_code)]

mod catalogs;
mod doctor;
mod export;
mod exports;
mod hybrid;
mod import;
mod ledger;
pub mod merge;
pub mod notes;
mod publish;
mod queue;
mod sheet;
mod space;
mod stand;
mod synced;
mod truth;
mod view;

pub use catalogs::{CatalogFile, Family, Unread, catalogs, read_by};
pub use doctor::{ID, check};
pub use export::export;
pub use exports::Exports;
pub use hybrid::{Gathered, Hybrid};
pub use import::{Imported, ImportedSheet, import};
pub use ledger::StoreLedger;
pub use notes::{Comment, Event, Notes};
pub use publish::{PublishError, Published, publish};
pub use queue::{Choice, Conflict, Listing, Mismatch, Queue, Queued, Settled};
pub use sheet::{Edit, Held, SheetError, Sheets, Stored};
pub use space::{Kind, Space};
pub use synced::{Synced, SyncedSheet, Unchosen};
pub use truth::{Mode, Truthful, Unreached};
pub use view::{Away, Unmade, View, believed};
