//! Prints the core crates, one to a line, from the one table that places every
//! crate, for the wasm32 step that builds them.

#![forbid(unsafe_code)]

use std::io::Write;
use std::process::ExitCode;

use reef_arch::table::TABLE;

fn main() -> ExitCode {
    let mut out = std::io::stdout().lock();
    let written = TABLE
        .core_crates()
        .try_for_each(|name| writeln!(out, "{name}"));
    // A list that was cut short is no list: the step that asked fails.
    ExitCode::from(u8::from(written.is_err()))
}
