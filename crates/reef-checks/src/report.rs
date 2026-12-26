//! What the gate found, as a `lunarlight-doctor` report.
//!
//! Each check is a check of the report, by its name in `[checks]`. What fails
//! one at `error` is a failure, and at `warn` a warning. A problem of a text
//! is a finding of its own, at its catalog's file; a key that is missing,
//! unused, an orphan or outdated is one of a list, one finding for each file
//! and language. A check that cannot run says why, so that its silence is not
//! taken for a pass. Each renderer of the report escapes what it quotes from
//! a catalog, as its reader needs.

use lunarlight_doctor::{Finding, Location, Report, Status};
use reef_config::{Check, Config, Severity};
use reef_model::{Key, Locale};

use crate::problem::Problem;
use crate::project::{Checked, Project, Usages};

/// The name the report goes by.
pub const NAME: &str = "reef check";

/// Something the gate found, before it is a finding of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) check: Check,
    pub(crate) severity: Severity,
    /// The file it is in.
    pub(crate) path: String,
    /// The language of that file.
    pub(crate) locale: Locale,
    pub(crate) said: Said,
}

/// What was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Said {
    /// Keys of the file, in its order.
    Keys(Vec<Key>),
    /// A problem of the text of one key.
    Text {
        /// The key.
        key: Key,
        /// What is wrong with its text.
        problem: Problem,
    },
}

/// What `check` is called in a report, what failing it means, and what to
/// do about it.
const fn described(check: Check) -> (&'static str, &'static str, &'static str) {
    match check {
        Check::Missing => (
            "Missing translations",
            "the app shows the source text, or the key, in their place",
            "translate them, with `reef translate` or by hand",
        ),
        Check::Unused => (
            "Unused keys",
            "they are kept and translated for nothing, or code asks for them in a way the scan does not read",
            "remove them, or name the keys code builds in `dynamic` of `[scan]`",
        ),
        Check::Orphans => (
            "Orphan keys",
            "no source text says what they should say, and the app does not ask for them",
            "remove them, or give them a source text",
        ),
        Check::Outdated => (
            "Outdated translations",
            "they translate a source text that has changed since",
            "translate them again, with `reef translate --outdated` or by hand",
        ),
        Check::Placeholders => (
            "Placeholders",
            "the app fills in other values than the source asks for, or shows a placeholder as it is",
            "write each placeholder of the source as the source writes it",
        ),
        Check::Markup => (
            "Markup",
            "the text shows other markup than its source, or broken markup",
            "keep the tags and the markup of the source",
        ),
        Check::Syntax => (
            "Syntax",
            "the app cannot show the message",
            "write it so that its syntax reads",
        ),
        Check::Plurals => (
            "Plurals",
            "a count shows the wrong form, or none",
            "write a text for each plural category the language has, and for no other",
        ),
        Check::Glossary => (
            "Glossary",
            "a term is not translated as the project agreed",
            "write the glossary's translation, or change the glossary",
        ),
        Check::Formality => (
            "Formality",
            "the reader is addressed otherwise than elsewhere in the app",
            "address the reader as the style guide says",
        ),
        Check::Length => (
            "Length",
            "the text may not fit where it is shown",
            "shorten it, or raise the limit",
        ),
        Check::Hardcoded => (
            "Hard-coded text",
            "the app shows text no translator sees",
            "move it into a catalog",
        ),
    }
}

/// The report of `found` in `project`, with what was passed over, the checks
/// that could not run, and how much was checked.
pub(crate) fn reported(
    project: &Project,
    config: &Config,
    usages: &Usages,
    mut found: Vec<Found>,
    checked: &Checked,
) -> Report {
    let mut report = Report::new(NAME);
    // What the gate cannot read, it cannot say passes: whatever its checks
    // are set to, the file fails it.
    for (notes, status, id, title, before, means, todo) in [
        (
            &project.passed,
            Status::Fail,
            "read",
            "A file",
            "passed over: ",
            "nothing of it is checked",
            "put it right, and run again",
        ),
        (
            &project.unkept,
            Status::Fail,
            "state",
            "A state sidecar",
            "",
            "where each translation of its catalog stands is not known, so `outdated` is not \
             checked there",
            "put it right, or remove the line it names, and run again",
        ),
        (
            &project.conflicts,
            Status::Warn,
            "conflict",
            "A key in conflict",
            "",
            "two branches moved where its translation stands apart, and nothing of it is written \
             until someone chooses",
            "choose where it stands",
        ),
    ] {
        for note in notes {
            let finding = Finding::said(status, format!("{before}{}", note.what))
                .with_means(means)
                .with_todo(todo)
                .at(Location::in_file(note.path.clone()));
            report.push(id, title, finding);
        }
    }
    found.sort_by(|one, other| {
        let at = |found: &Found| (found.check, found.path.clone(), found.locale.to_string());
        at(one).cmp(&at(other))
    });
    for found in found {
        let (title, means, todo) = described(found.check);
        let what = match &found.said {
            Said::Keys(keys) => listed(found.check, &found.locale, keys),
            Said::Text { key, problem } => {
                let when = if problem.when.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", problem.when)
                };
                format!("`{key}` in {}{when}: {}", found.locale, problem.what)
            }
        };
        let status = if found.severity == Severity::Error {
            Status::Fail
        } else {
            Status::Warn
        };
        let finding = Finding::said(status, what)
            .with_means(means)
            .with_todo(todo)
            .at(Location::in_file(found.path));
        report.push(found.check.name(), title, finding);
    }
    let source = &config.project.source;
    let runs = |check: Check| config.checks.severity(check, source) != Severity::Off;
    if let (Usages::Unscanned(why), true) = (usages, runs(Check::Unused)) {
        let (title, ..) = described(Check::Unused);
        report.push(Check::Unused.name(), title, Finding::skip(why.clone()));
    }
    if config.hardcoded.enabled && runs(Check::Hardcoded) {
        let (title, ..) = described(Check::Hardcoded);
        let why = "text written in code is not looked for yet: the check waits for R2.2, \
                   which finds it";
        report.push(Check::Hardcoded.name(), title, Finding::skip(why));
    }
    let said = format!(
        "{} messages in {} catalogs of the source language, held to {} languages",
        checked.messages, checked.catalogs, checked.locales
    );
    report.push("checked", "What was checked", Finding::ok(said));
    report
}

/// What a finding of `check` says of `keys`, in `locale`.
fn listed(check: Check, locale: &Locale, keys: &[Key]) -> String {
    let count = keys.len();
    let keys: Vec<String> = keys.iter().map(|key| format!("`{key}`")).collect();
    let keys = keys.join(", ");
    match check {
        Check::Unused => format!("{count} used by no code: {keys}"),
        Check::Orphans => format!("{count} in {locale} and not in the source: {keys}"),
        Check::Outdated => format!("{count} in {locale} whose source changed since: {keys}"),
        _ => format!("{count} not translated into {locale}: {keys}"),
    }
}

#[cfg(test)]
mod tests;
