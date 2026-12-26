//! `reef check`: the gate. Every catalog held to its source and to
//! `[checks]`, language by language, and reported as `reef doctor` reports.
//!
//! It reads the project's files and its code where they are, and asks
//! nothing of any service: no engine is built and no request is sent.

use std::convert::identity;
use std::fs;
use std::path::Path;

use lunarlight_clock::SystemClock;
use lunarlight_doctor::ExitCodes;
use lunarlight_files_std::Directory;
use lunarlight_shown::Shown;
use reef_checks::Usages;
use reef_config::{Check, Config, Severity};
use reef_engines::project::{self, Asked, Project};

use crate::doctor::Format;
use crate::translate::{index, locales, mistakes, prefixed};
use crate::walk;

/// How it is used.
pub(crate) const USAGE: &str = "usage: reef check [--config <file>] \
                                [--locale <tag>[,<tag>…]] \
                                [--format text|json|github|markdown|sarif]";

/// What `reef check` was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Options {
    /// The languages to check, or every language of the project.
    pub(crate) asked: Asked,
    /// The configuration, from the project's root.
    pub(crate) config: String,
    /// How the report is written.
    pub(crate) format: Format,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            asked: Asked::default(),
            config: "reef.toml".to_owned(),
            format: Format::Text,
        }
    }
}

/// The options `arguments` give.
///
/// # Errors
///
/// An option that is not one, or one without its value or with a value it
/// does not take.
pub(crate) fn options(arguments: &[&str]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut rest = arguments.iter().copied();
    while let Some(argument) = rest.next() {
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (argument, None),
        };
        let mut value = || {
            inline
                .or_else(|| rest.next())
                .map(str::to_owned)
                .ok_or_else(|| format!("`{name}` needs a value"))
        };
        match name {
            "--locale" => options.asked.locales.extend(locales(&value()?)?),
            "--config" => options.config = value()?,
            "--format" => {
                let value = value()?;
                options.format = Format::named(&value).ok_or_else(|| {
                    format!(
                        "`{value}` is no format of the report; write text, json, github, \
                         markdown or sarif"
                    )
                })?;
            }
            other => return Err(format!("`{other}` is not an option of reef check")),
        }
    }
    Ok(options)
}

/// What stops a check before it holds anything to the gate: the exit code
/// and why.
type Stop = (u8, String);

/// Runs `reef check` with `arguments` on the project at `root`, and answers
/// its exit code and what there is to say: the report, with 1 where a check
/// set to `error` failed and 0 otherwise, or why it could not start, with 2.
pub(crate) fn check(root: &Path, arguments: &[&str]) -> (u8, String) {
    let options = match options(arguments) {
        Ok(options) => options,
        Err(error) => return (2, format!("reef check: {}\n{USAGE}", Shown(&error))),
    };
    // Read before the runtime starts, so no file is read blocking a task.
    let file = options.config.as_str();
    let text = match fs::read_to_string(root.join(file)) {
        Ok(text) => text,
        Err(error) => {
            return stopped(format!(
                "{file} cannot be read: {error}; `reef init` writes one"
            ));
        }
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(prefixed("no runtime"))
        .map_err(stopped);
    runtime.map_or_else(identity, |runtime| {
        let ran = runtime.block_on(run(root, &options, &text));
        ran.unwrap_or_else(identity)
    })
}

/// A check stopped before it held anything to the gate, and `what` stopped
/// it, in one line, with each control character written as its escape.
fn stopped(what: impl Into<String>) -> Stop {
    let what: String = what.into();
    (2, format!("reef check: {}", Shown(&what)))
}

async fn run(root: &Path, options: &Options, text: &str) -> Result<Stop, Stop> {
    let file = options.config.as_str();
    let config = reef_config::read(file, text)
        .map_err(|errors| (2, format!("reef check: {}", mistakes(&errors))))?;
    let config = options.asked.narrow(&config).map_err(stopped)?;
    let paths = walk::files(root);
    let files = Directory::new(root);
    let project = Project {
        config: &config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let gathered = project::gather(&project, &options.asked, &SystemClock)
        .await
        .map_err(|error| stopped(error.to_string()))?;
    let usages = usages(root, &config, &paths, &gathered);
    let report = reef_checks::check(&gathered, &config, &usages);
    let written = options.format.render(&report);
    Ok((report.exit_code(ExitCodes::FAILURES), written))
}

/// The keys the code of the project at `root` uses, among those of
/// `gathered`'s catalogs. The code is read only where `unused` is checked,
/// and only where `[scan]` names the frameworks that say how it asks for a
/// key.
fn usages(
    root: &Path,
    config: &Config,
    paths: &[String],
    gathered: &reef_checks::Project,
) -> Usages {
    let source = &config.project.source;
    if config.checks.severity(Check::Unused, source) == Severity::Off {
        return Usages::Unscanned("`unused` is off".to_owned());
    }
    if config.frameworks.is_empty() {
        return Usages::Unscanned(
            "no framework is named in `frameworks` of `[scan]`, so nothing says how the code \
             asks for a key; name them, or set `unused = \"off\"` in `[checks]`"
                .to_owned(),
        );
    }
    let (index, _) = index(root, config, paths);
    let sources = gathered.sources.iter();
    let keys: reef_scan::Keys = sources
        .flat_map(|source| source.catalog.entries.iter().map(|entry| entry.key.clone()))
        .collect();
    let used = index.used(&keys).into_iter().cloned().collect();
    Usages::Scanned(used)
}

#[cfg(test)]
mod tests;
