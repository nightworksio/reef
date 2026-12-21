//! The architecture rules of this workspace, held as tests.
//!
//! A rule that is only written down is kept until the first deadline.
//! `lunarlight-arch` has the rules: it reads the dependency graph and every
//! `src/` as tokens, and names every place the workspace breaks one. What is
//! Reef's own is [`table`], which places every crate, and is the one place
//! the facts live.

#![forbid(unsafe_code)]

pub mod table;
