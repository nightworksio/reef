//! The architecture rules of this workspace, held as tests.
//!
//! A rule that is only written down is kept until the first deadline, so each
//! one is a function here that names every place the workspace breaks it, and
//! a test that fails while any place is named. [`graph`] reads the dependency
//! graph, [`source`] reads every `src/` as tokens, and [`table`] is the one
//! place the facts live.

#![forbid(unsafe_code)]

pub mod graph;
pub mod source;
pub mod table;
pub mod workspace;

pub use workspace::{ReadError, Workspace};
