//! Reef's Cloudflare Worker: the server of `reef serve`, its files on a branch
//! of the project's repository and its state in D1 or a Durable Object.
//!
//! - [`Told`] is what the Worker is deployed with: the project's `reef.toml`,
//!   its variables and its secrets, each by the name `.docs/spec/worker.md`
//!   gives it. What the layer cannot serve is refused here, in the words of
//!   `reef doctor`.
//! - [`Branch`] is the project's files: listed at one commit, and an edit of
//!   several of them written as one commit, only where each still is what the
//!   edit read.
//! - `keep` brings the branch and the store together every so many minutes,
//!   where the truth is in the store, and has what was edited on the branch
//!   brought by a pull request (`pull`).
//! - [`Told::served`] is the application: `reef-server`'s handlers and
//!   `reef-auth`'s sign-in, over whatever SQL database and client it is handed.
//!
//! All of that is plain Rust, tested natively. What asks the Worker's runtime
//! for its bindings is one module, built for `wasm32-unknown-unknown` alone,
//! and `.github/scripts/worker.sh` starts the module it makes in the runtime
//! itself.

#![forbid(unsafe_code)]

mod branch;
mod keep;
mod pages;
mod pull;
mod served;
#[cfg(test)]
mod testing;
mod told;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod worker;

pub use branch::Branch;
pub use served::{Jobs, Served, outward};
pub use told::{Kept, Told};
