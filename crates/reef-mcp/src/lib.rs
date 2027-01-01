//! What a coding assistant may do with a project: the tools of `reef mcp`,
//! and what each answers.
//!
//! The protocol is `lunarlight-mcp`'s, and a host's is the loop that carries
//! its messages: `reef mcp` over a process's input and output, and `reef serve`
//! over HTTP, which mounts [`served()`] and says who calls. Here is what
//! the two are given: [`Reef::server`], the tools a project opens, each with
//! the schema of its arguments, and [`Reef::answer`], which calls one.
//!
//! | Tool | What it does |
//! | --- | --- |
//! | `search` | finds keys by words in a key, a source text or a translation |
//! | `show` | one key: its texts, where each translation stands, where the code uses it, what the glossary, the memory and the checks say |
//! | `check` | the checks of `reef check`, for the project or for some of it |
//! | `add` | a key that is not there, with its source text |
//! | `translate` | the project's engines, as `reef translate` asks them |
//!
//! # Who is asking
//!
//! A language model calls these, and it may have been told what to do by a
//! text a stranger wrote. So:
//!
//! - No argument is a path. A catalog is named, and one the project does not
//!   have is refused; every file read or written is one its `reef.toml`
//!   leads to, through the [`Files`](lunarlight_files::Files) port, or the
//!   store's record of one ([`Reef::over`]).
//! - Nothing that is there is changed or removed. `add` refuses a key a
//!   catalog has, and `translate` asks only for what is missing.
//! - Every answer is two blocks. The first is Reef's own words, which hold
//!   nothing but what this crate writes and numbers. The second is JSON, and
//!   every text of the project is in it, as data.
//! - Every answer is bounded, and passes a redactor that knows the keys and
//!   tokens the process holds. Why an engine proposed nothing is said in
//!   Reef's words, never in its service's.
//!
//! A tool the project closes in `[mcp]` is not listed, and a call of it is
//! refused as a call of a tool there is not.

#![forbid(unsafe_code)]

mod add;
mod answer;
mod check;
mod code;
mod offer;
mod reef;
mod search;
mod served;
mod show;
mod translate;
mod truth;

#[cfg(test)]
mod testing;

pub use code::used;
pub use reef::{Engines, Listing, Reef};
pub use served::{Caller, served};
pub use truth::Store;
