//! The `reef` binary.

#![forbid(unsafe_code)]

mod check;
mod database;
mod doctor;
mod edit;
mod forge;
mod import;
mod init;
mod invite;
mod mcp;
mod pages;
mod pseudo;
mod publish;
mod report;
mod screenshots;
mod serve;
mod server;
mod sync;
mod translate;
mod typed;
mod walk;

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
    let usage = || {
        let check = check::USAGE.trim_start_matches("usage: ");
        let translate = translate::USAGE.trim_start_matches("usage: ");
        let typed = typed::USAGE;
        let (edit, serve, invite) = (edit::USAGE, serve::USAGE, invite::USAGE);
        let (pseudo, screenshots, mcp) = (pseudo::USAGE, screenshots::USAGE, mcp::USAGE);
        let (import, sync, publish) = (import::USAGE, sync::USAGE, publish::USAGE);
        let said = format!(
            "{USAGE}\n       {check}\n       {translate}\n       {typed}\n       {pseudo}\n       \
             {screenshots}\n       {import}\n       {sync}\n       {publish}\n       {edit}\n       \
             {serve}\n       {invite}\n       {mcp}"
        );
        (2, String::new(), said)
    };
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
        // The gate's report goes to the standard output, whatever it found,
        // and each way it is written escapes what it quotes from a catalog
        // as its reader needs; what stopped it before it checked anything,
        // to the standard error.
        ["check", options @ ..] => {
            let (code, said) = check::check(".".as_ref(), options);
            if code == 2 {
                (code, String::new(), said)
            } else {
                (code, said, String::new())
            }
        }
        // A run's report goes to the standard output, whatever it found;
        // what stopped it before it asked anything, to the standard error.
        ["translate", options @ ..] => {
            let (code, said) = translate::translate(".".as_ref(), options, &variables());
            let said = ShownLines(&said).to_string();
            if code == 2 {
                (code, String::new(), said)
            } else {
                (code, said, String::new())
            }
        }
        // The types go to files; what was written, or what `--check` finds
        // stale, is named with what the project calls it.
        ["typed", options @ ..] => match typed::typed(".".as_ref(), options) {
            Ok(said) => (0, ShownLines(&said).to_string(), String::new()),
            Err(error) => {
                let (code, said) = if error.is::<typed::Usage>() {
                    (2, error.to_string())
                } else {
                    (1, format!("reef typed: {error}"))
                };
                (code, String::new(), ShownLines(&said).to_string())
            }
        },
        // The test language goes to files, and what became of each is said.
        ["pseudo", options @ ..] => ended("pseudo", pseudo::pseudo(".".as_ref(), options)),
        ["import", options @ ..] => reported(
            "import",
            import::import(".".as_ref(), options, &variables()),
        ),
        ["sync", options @ ..] => reported("sync", sync::sync(".".as_ref(), options, &variables())),
        ["publish", options @ ..] => ended(
            "publish",
            publish::publish(".".as_ref(), options, &variables()),
        ),
        // The pictures go to files, and which texts have none is said.
        ["screenshots", options @ ..] => ended(
            "screenshots",
            screenshots::screenshots(".".as_ref(), options, &variables(), &screenshots::browse),
        ),
        // A server says what it does on the standard error as it runs, and
        // what stopped it there too.
        ["edit", options @ ..] => ended("edit", edit::edit(".".as_ref(), options, &variables())),
        ["serve", options @ ..] => {
            ended("serve", serve::serve(".".as_ref(), options, &variables()))
        }
        // An invite's link is written to the standard output, this once.
        ["invite", options @ ..] => ended(
            "invite",
            invite::invite(".".as_ref(), options, &variables()),
        ),
        // The protocol alone goes to the standard output, as it runs.
        ["mcp", options @ ..] => ended("mcp", mcp::mcp(".".as_ref(), options, &variables())),
        ["--version"] => (
            0,
            format!("reef {}", env!("CARGO_PKG_VERSION")),
            String::new(),
        ),
        _ => usage(),
    }
}

/// The variables the process was started with.
fn variables() -> translate::Environment {
    translate::Environment {
        vars: std::env::vars().collect(),
    }
}

/// How `command` ended, which brings the files and the store together: its
/// report goes to the standard output, whatever it found, and what stopped it
/// before it looked at a message, to the standard error.
fn reported(command: &str, outcome: Result<(u8, String), server::Stopped>) -> (u8, String, String) {
    match outcome {
        Ok((code, said)) => (code, ShownLines(&said).to_string(), String::new()),
        Err(stopped) => {
            let said = format!("reef {command}: {stopped}");
            (2, String::new(), ShownLines(&said).to_string())
        }
    }
}

/// How `command` ended: what it said, or what stopped it. Either may name
/// what the project holds, which must not drive the terminal.
fn ended(command: &str, outcome: Result<String, server::Stopped>) -> (u8, String, String) {
    match outcome {
        Ok(said) => (0, ShownLines(&said).to_string(), String::new()),
        Err(stopped) => {
            let said = format!("reef {command}: {stopped}");
            (stopped.code(), String::new(), ShownLines(&said).to_string())
        }
    }
}
