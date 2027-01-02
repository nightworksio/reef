//! The editor: what a person sees of Reef in a browser, and what it decides.
//!
//! Everything that decides is here, plain Rust that knows of no browser and
//! is tested natively. What draws and fetches is the binary's `page` module,
//! compiled for wasm32 alone: it holds what these modules answer, shows it,
//! and tells them what was typed and pressed.
//!
//! What is Reef's own:
//!
//! - [`api`]: what `reef-server` and the sign-in are asked, and what they
//!   answer.
//! - [`route`]: the address of each page, read and written.
//! - [`queue`]: the messages of a language, narrowed, and the ones before and
//!   after a message.
//! - [`draft`]: a translation as a person types it, and what a save of it
//!   sends.
//! - [`kept`]: a draft kept in the browser until it is saved: what is kept,
//!   when it is offered back and when it is dropped.
//! - [`beside`]: which translation from beside a message a key takes up.
//! - [`keys`]: the shortcuts of a message's page, and what each does.
//! - [`picked`]: the messages of a queue somebody selected, and what came of
//!   each.
//! - [`sides`]: what each side of a conflict changed.
//! - [`invites`]: what an admin may give by an invite, a form as it is filled
//!   in, and who has no page of invites.
//! - [`passkeys`]: the passkeys somebody signs in with, and what a browser that
//!   has none is said to lack.
//! - [`access`]: what an access key for an assistant may be for, a form as it is
//!   filled in, and who has no page of keys.
//! - [`words`]: how a state, a condition and a role are said to somebody who
//!   is no developer.
//!
//! What any editor would need, until Lunarlight's crates take its place
//! (LUNARLIGHT-ADDITIONS), names nothing of the above:
//!
//! - [`walk`]: a list walked with the keyboard.
//! - [`steps`]: what was replaced, put back.

#![forbid(unsafe_code)]

pub mod access;
pub mod api;
pub mod beside;
pub mod draft;
pub mod invites;
pub mod kept;
pub mod keys;
pub mod passkeys;
pub mod picked;
pub mod queue;
pub mod route;
pub mod sides;
pub mod steps;
pub mod walk;
pub mod words;
