//! What the gate found, as a `lunarlight-doctor` report.
//!
//! Each check is a check of the report, by its name in `[checks]`. What fails
//! one at `error` is a failure, and at `warn` a warning. A problem of a text
//! is a finding of its own, at its catalog's file; a key that is missing,
//! unused, an orphan or outdated is one of a list, one finding for each file
//! and language, and so is a text the code of a file shows. A check that
//! cannot run says why, so that its silence is not taken for a pass. Each
//! renderer of the report escapes what it quotes from a catalog, as its reader
//! needs.

use lunarlight_doctor::{Finding, Location, Report, Status};
use lunarlight_redact::Redactor;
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
    /// Keys the code in the file asks for, which no catalog has.
    Asked {
        /// The keys.
        asked: Vec<Asked>,
        /// Whether that is certain.
        sure: bool,
    },
    /// Texts the code in the file shows as it writes them, by their first line.
    Written(Vec<Asked>),
    /// The file has no file of the source language beside it.
    Unsourced,
}

/// A key some code asks for, or a text it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asked {
    /// The key or the text, as the code writes it.
    pub(crate) key: String,
    /// Each line that does, in order.
    pub(crate) lines: Vec<u32>,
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
        Check::Unknown => (
            "Unknown keys",
            "whoever uses the app sees the key where a text should be",
            "add the key to a catalog, or ask for the one that is there; name a key that is \
             kept elsewhere, as a package's, in `dynamic` of `[scan]`",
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
            "move it into a catalog; where it is not to be translated, say so in a comment that \
             starts with `reef-ignore`",
        ),
    }
}

/// What a report says of a file rather than of a check: the code it goes by,
/// what it is called, what it means and what to do about it.
const READ: Explained = Explained {
    code: "read",
    title: "A file",
    means: "nothing of it is checked",
    todo: "put it right, and run again",
};
const STATE: Explained = Explained {
    code: "state",
    title: "A state sidecar",
    means: "where each translation of its catalog stands is not known, so `outdated` is not \
            checked there",
    todo: "put it right, or remove the line it names, and run again",
};
/// What is said of a `[[catalog]]` that leads to no file of the source language.
pub(crate) const SOURCE: Explained = Explained {
    code: "source",
    title: "A catalog without a source",
    means: "nothing of it is checked or translated",
    todo: "put its `path` right, or name the files of the source language as its `source` where \
           they are elsewhere; no file is looked for behind a link, nor in `node_modules`, \
           `target` or a directory whose name starts with a dot",
};
const CONFLICT: Explained = Explained {
    code: "conflict",
    title: "A key in conflict",
    means: "two branches moved where its translation stands apart, and nothing of it is written \
            until someone chooses",
    todo: "choose where it stands",
};

/// Every check, in the order of `[checks]`.
const CHECKS: [Check; 13] = [
    Check::Missing,
    Check::Unused,
    Check::Unknown,
    Check::Orphans,
    Check::Outdated,
    Check::Placeholders,
    Check::Markup,
    Check::Syntax,
    Check::Plurals,
    Check::Glossary,
    Check::Formality,
    Check::Length,
    Check::Hardcoded,
];

/// What a finding of a report is about, whatever it found: each check of
/// `[checks]` by its name, and what is said of a file that could not be read
/// (`read`), of a catalog without a source (`source`), of a state sidecar
/// (`state`) and of a key in conflict (`conflict`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Explained {
    /// The code of the finding, as the report writes it.
    pub code: &'static str,
    /// What it is called.
    pub title: &'static str,
    /// What failing it means.
    pub means: &'static str,
    /// What to do about it.
    pub todo: &'static str,
}

/// Every code a finding of a report may go by, explained.
pub fn explained() -> impl Iterator<Item = Explained> {
    let checks = CHECKS.into_iter().map(|check| {
        let (title, means, todo) = described(check);
        Explained {
            code: check.name(),
            title,
            means,
            todo,
        }
    });
    checks.chain([READ, SOURCE, STATE, CONFLICT])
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
    for sourceless in &project.unsourced.catalogs {
        report.push(SOURCE.code, SOURCE.title, sourceless.finding(config));
    }
    // What the gate cannot read, it cannot say passes: whatever its checks
    // are set to, the file fails it.
    for (notes, status, about, before) in [
        (&project.passed, Status::Fail, READ, "passed over: "),
        (&project.unkept, Status::Fail, STATE, ""),
        (&project.conflicts, Status::Warn, CONFLICT, ""),
    ] {
        for note in notes {
            let finding = Finding::said(status, format!("{before}{}", note.what))
                .with_means(about.means)
                .with_todo(about.todo)
                .at(Location::in_file(note.path.clone()));
            report.push(about.code, about.title, finding);
        }
    }
    found.sort_by(|one, other| {
        let at = |found: &Found| (found.check, found.path.clone(), found.locale.to_string());
        at(one).cmp(&at(other))
    });
    let redactor = Redactor::builder().build().ok();
    let source = &config.project.source;
    for found in found {
        let (title, mut means, mut todo) = described(found.check);
        if found.said == Said::Unsourced {
            means = "nothing of it is checked or translated again";
            todo = "give it a file in the source language, or remove it";
        }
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
            Said::Asked { asked, sure } => unknown(asked, *sure),
            Said::Written(texts) => hardcoded(texts, redactor.as_ref()),
            Said::Unsourced => {
                format!("a file in {} with none beside it in {source}", found.locale)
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
            .at(match &found.said {
                Said::Asked { asked, .. } | Said::Written(asked) => first(found.path, asked),
                Said::Keys(_) | Said::Text { .. } | Said::Unsourced => {
                    Location::in_file(found.path)
                }
            });
        report.push(found.check.name(), title, finding);
    }
    let runs = |check: Check| config.checks.severity(check, source) != Severity::Off;
    if let Usages::Unscanned(why) = usages {
        let unread = [Check::Unused, Check::Unknown].into_iter();
        let text = [Check::Hardcoded].into_iter();
        let text = text.filter(|_| config.looks_for_text());
        for check in unread.filter(|check| runs(*check)).chain(text) {
            let (title, ..) = described(check);
            report.push(check.name(), title, Finding::skip(why.clone()));
        }
    }
    let said = format!(
        "{} messages in {} catalogs of the source language, held to {} languages",
        checked.messages, checked.catalogs, checked.locales
    );
    // Of no catalog there is nothing to say that it is right.
    let finding = if checked.catalogs == 0 {
        Finding::warn(
            said,
            "nothing here says that a translation is right",
            "add a `[[catalog]]` to `reef.toml`, or put right what is said of those it has",
        )
    } else {
        Finding::ok(said)
    };
    report.push("checked", "What was checked", finding);
    report
}

/// What a finding says of the keys `asked` for in one file that no catalog
/// has, or that perhaps none has where it is not `sure`.
fn unknown(asked: &[Asked], sure: bool) -> String {
    let each: Vec<String> = asked.iter().map(|one| placed(&one.key, one)).collect();
    let each = each.join(", ");
    if sure {
        format!("no catalog has {each}")
    } else {
        format!("{} that perhaps no catalog has: {each}", asked.len())
    }
}

/// `named`, with the lines of what it names.
fn placed(named: &str, at: &Asked) -> String {
    let lines: Vec<String> = at.lines.iter().map(ToString::to_string).collect();
    let line = if lines.len() == 1 { "line" } else { "lines" };
    format!("`{named}` ({line} {})", lines.join(", "))
}

/// The most texts of one file that a finding quotes, and the most characters
/// of each.
const QUOTED: usize = 10;
const LONGEST: usize = 60;

/// What a finding says of the `texts` the code of one file shows: the first of
/// them, each cut where it is long, and how many there are.
///
/// Code may hold a credential it should not, and a report is read by more
/// people than the code is. So each text passes the redactor whole, before it
/// is cut, and none is quoted without one.
fn hardcoded(texts: &[Asked], redactor: Option<&Redactor>) -> String {
    let quoted = texts.iter().take(QUOTED).map(|one| {
        let clean = redactor.map_or("…".into(), |redactor| redactor.text(&one.key));
        let mut said: String = clean.chars().take(LONGEST).collect();
        if clean.chars().nth(LONGEST).is_some() {
            said.push('…');
        }
        placed(&said, one)
    });
    let quoted: Vec<String> = quoted.collect();
    let rest = match texts.len().saturating_sub(QUOTED) {
        0 => String::new(),
        rest => format!(", and {rest} more"),
    };
    format!(
        "{} written in the code: {}{rest}",
        texts.len(),
        quoted.join(", ")
    )
}

/// The first line of the file at `path` that has one of `asked`, each of which
/// has one.
fn first(path: String, asked: &[Asked]) -> Location {
    let lines = asked.iter().flat_map(|asked| &asked.lines);
    Location::at_line(path, lines.min().copied().unwrap_or(1))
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
