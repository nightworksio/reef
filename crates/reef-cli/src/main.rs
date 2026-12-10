//! The `reef` binary.

#![forbid(unsafe_code)]

mod init;

use std::io::Write;
use std::process::ExitCode;

use lunarlight_shown::ShownLines;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (code, said) = match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["init"] => match init::init(".".as_ref()) {
            Ok(said) => (0, said),
            Err(error) => (1, format!("reef init: {error}")),
        },
        _ => (2, "usage: reef init".to_owned()),
    };
    // What is said names what the project holds, which must not drive the
    // terminal.
    let said = ShownLines(&said);
    // Nobody is left to tell when this cannot be written.
    let _ = if code == 0 {
        writeln!(std::io::stdout(), "{said}")
    } else {
        writeln!(std::io::stderr(), "{said}")
    };
    ExitCode::from(code)
}
