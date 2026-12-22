//! The `reef` binary.

#![forbid(unsafe_code)]

mod doctor;
mod init;

use std::io::Write;
use std::process::ExitCode;

use lunarlight_shown::ShownLines;

/// How `reef` is used.
const USAGE: &str = "usage: reef init\n       \
                     reef doctor [--config <file>] [--layer actions|serverless|container] \
                     [--format text|json|github|markdown|sarif]";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let (code, out, err) = run(&arguments);
    // Nobody is left to tell when this cannot be written.
    if !out.is_empty() {
        let _ = writeln!(std::io::stdout(), "{}", out.trim_end_matches('\n'));
    }
    if !err.is_empty() {
        let _ = writeln!(std::io::stderr(), "{}", err.trim_end_matches('\n'));
    }
    ExitCode::from(code)
}

/// What `reef` answers `arguments` with: its exit code, and what it writes
/// to its standard output and to its standard error.
fn run(arguments: &[&str]) -> (u8, String, String) {
    let usage = || (2, String::new(), USAGE.to_owned());
    match arguments {
        // What is said names what the project holds, which must not drive
        // the terminal.
        ["init"] => match init::init(".".as_ref()) {
            Ok(said) => (0, ShownLines(&said).to_string(), String::new()),
            Err(error) => {
                let said = format!("reef init: {error}");
                (1, String::new(), ShownLines(&said).to_string())
            }
        },
        // Each way the report is written keeps what it quotes from driving
        // the terminal or the run's log, as its reader needs. The report is
        // written whatever it found, so that a CI reads it.
        ["doctor", options @ ..] => doctor::doctor(".".as_ref(), options)
            .map_or_else(usage, |(code, report)| (code, report, String::new())),
        ["--version"] => (
            0,
            format!("reef {}", env!("CARGO_PKG_VERSION")),
            String::new(),
        ),
        _ => usage(),
    }
}
