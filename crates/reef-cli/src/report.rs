//! What a run of `reef translate` says: in the `lunarlight-doctor` format,
//! as lines for a person, annotations in the GitHub Action, and the
//! Markdown of a pull request.

use std::collections::BTreeMap;
use std::fmt::Write;

use lunarlight_doctor::{ExitCodes, Finding, Location, Report, Status};
use lunarlight_redact::Redactor;
use lunarlight_shown::Shown;
use reef_engines::Unbuilt;
use reef_engines::project::{Came, Note, Plan, Reported, Translated};

use crate::forge::Delivered;

/// The name every report goes by.
const NAME: &str = "reef translate";

/// What a dry run would ask for, file by file, and what it passed over.
pub(crate) fn planned(plan: &Plan) -> String {
    let mut by_file: BTreeMap<(&str, String), Vec<&str>> = BTreeMap::new();
    for asking in plan.asking() {
        let keys = by_file
            .entry((asking.path, asking.locale.to_string()))
            .or_default();
        keys.push(asking.key.as_str());
    }
    let mut said = String::new();
    let count: usize = by_file.values().map(Vec::len).sum();
    let _ = writeln!(
        said,
        "{count} messages would be asked for; nothing is asked or written."
    );
    for ((path, locale), keys) in by_file {
        let path = Shown(path);
        let _ = writeln!(said, "\n{path} ({locale}), {}:", keys.len());
        for key in keys {
            let _ = writeln!(said, "  {}", Shown(key));
        }
    }
    for note in plan.notes() {
        let (path, what) = (Shown(&note.path), Shown(&note.what));
        let _ = writeln!(said, "\npassed over: {path}: {what}");
    }
    said.trim_end().to_owned()
}

/// What a run has to say before it writes anything: what it passed over,
/// the engines it could not ask, and what it spent.
#[derive(Debug, Clone)]
pub(crate) struct Said {
    notes: Vec<Note>,
    unbuilt: Vec<Unbuilt>,
    spent: u64,
    /// What every text of the report passes before it is rendered, since
    /// a renderer's escapes could split a secret the redactor knows.
    redactor: Redactor,
}

impl Said {
    pub(crate) fn new(plan: &Plan, unbuilt: &[Unbuilt], spent: u64, redactor: &Redactor) -> Self {
        Self {
            notes: plan.notes().to_vec(),
            unbuilt: unbuilt.to_vec(),
            spent,
            redactor: redactor.clone(),
        }
    }

    /// The report of `translated`, and of where it went where that is
    /// known.
    fn report(&self, translated: &Translated, delivered: Option<&Delivered>) -> Report {
        let mut report = Report::new(NAME);
        let hide = |text: &str| hidden(&self.redactor, text);
        for unbuilt in &self.unbuilt {
            let finding = Finding::warn(
                hide(&unbuilt.to_string()),
                "a route that names it goes on to its next engine",
                "set what it needs, and run again for what it would have translated",
            );
            report.push("engine", "An engine", finding);
        }
        for note in &self.notes {
            let finding = Finding::warn(
                hide(&format!("passed over: {}", note.what)),
                "nothing of it is translated",
                "put it right, and run again",
            );
            report.push(
                "read",
                "A file",
                finding.at(Location::in_file(hide(&note.path))),
            );
        }
        messages(&mut report, &translated.messages, &self.redactor);
        if self.spent > 0 {
            let spent = format!("the engines were asked for about {} tokens", self.spent);
            report.push("spent", "What it cost", Finding::ok(spent));
        }
        if let Some(delivered) = delivered {
            delivered.report(&mut report, &self.redactor);
        }
        report
    }

    /// The exit code and what there is to say of `translated`, which went
    /// as `delivered` says: lines for a person, and in the GitHub Action
    /// (`actions`) its annotations too.
    pub(crate) fn finish(
        &self,
        translated: &Translated,
        delivered: &Delivered,
        actions: bool,
    ) -> (u8, String) {
        let report = self.report(translated, Some(delivered));
        let mut said = report.text().to_string();
        if actions {
            said.push_str(&report.github().to_string());
        }
        (report.exit_code(ExitCodes::FAILURES), said)
    }

    /// The Markdown of a pull request of `translated`.
    pub(crate) fn markdown(&self, translated: &Translated) -> String {
        self.report(translated, None).markdown().to_string()
    }
}

/// What came of each message, a finding for each that was not written and
/// one for each catalog of those that were.
fn messages(report: &mut Report, messages: &[Reported], redactor: &Redactor) {
    let hide = |text: &str| hidden(redactor, text);
    let mut written: BTreeMap<(&str, String), usize> = BTreeMap::new();
    let mut waiting: BTreeMap<(&str, String), Vec<&str>> = BTreeMap::new();
    let mut stopped: BTreeMap<(&str, String), Vec<&str>> = BTreeMap::new();
    for reported in messages {
        let at = (reported.path.as_str(), reported.locale.to_string());
        let key = reported.key.as_str();
        let here = Location::in_file(hide(&reported.path));
        let tried = tried(reported);
        match &reported.came {
            Came::Written { warnings, .. } => {
                *written.entry(at).or_default() += 1;
                for warning in warnings {
                    let finding = Finding::warn(
                        hide(&format!("`{key}` into {}: {warning}", reported.locale)),
                        "it is written all the same, as `[checks]` lets it be",
                        "look at it when it is reviewed",
                    );
                    report.push("warned", "A translation", finding.at(here.clone()));
                }
            }
            Came::Failed(problems) => {
                let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
                let why = if problems.is_empty() {
                    "no engine proposed one".to_owned()
                } else {
                    problems.join("; ")
                };
                let finding = Finding::fail(
                    hide(&format!(
                        "`{key}` into {} is not written: {why}{tried}",
                        reported.locale
                    )),
                    "no proposal passed the checks, so it is not translated",
                    "translate it by hand, or change its route, and run again",
                );
                report.push("failed", "A translation", finding.at(here));
            }
            Came::Refused(why) => {
                let finding = Finding::fail(
                    hide(&format!(
                        "`{key}` into {} is not written: {why}",
                        reported.locale
                    )),
                    "it passed the checks, and could not be kept",
                    "put that right, and run again",
                );
                report.push("refused", "A translation", finding.at(here));
            }
            Came::Queued => waiting.entry(at).or_default().push(key),
            Came::Stopped => stopped.entry(at).or_default().push(key),
        }
    }
    for ((path, locale), count) in written {
        let finding = Finding::ok(format!("{count} translated into {locale}"));
        report.push(
            "written",
            "Translations",
            finding.at(Location::in_file(hide(path))),
        );
    }
    for ((path, locale), keys) in waiting {
        let finding = Finding::warn(
            hide(&format!(
                "{} into {locale} wait for a person: {}",
                keys.len(),
                keys.join(", ")
            )),
            "its route asks people, or it may be sent to no engine",
            "translate them by hand",
        );
        report.push(
            "queued",
            "For people",
            finding.at(Location::in_file(hide(path))),
        );
    }
    for ((path, locale), keys) in stopped {
        let finding = Finding::warn(
            hide(&format!(
                "{} into {locale} were not asked for: {}",
                keys.len(),
                keys.join(", ")
            )),
            "the run's budget was spent first",
            "run again, or raise `budget` in `[context]`",
        );
        report.push(
            "stopped",
            "The budget",
            finding.at(Location::in_file(hide(path))),
        );
    }
}

/// `text` with every secret `redactor` knows of withheld: each text is
/// passed before it goes into the report, as it was written, so that no
/// renderer's escape splits a secret where the redactor would not see it.
fn hidden(redactor: &Redactor, text: &str) -> String {
    redactor.text(text).into_owned()
}

/// What each engine that had no proposal said, as a clause.
fn tried(reported: &Reported) -> String {
    let said: Vec<String> = reported
        .errors
        .iter()
        .map(|(engine, error)| format!("{engine}: {error}"))
        .collect();
    if said.is_empty() {
        String::new()
    } else {
        format!(" ({})", said.join("; "))
    }
}

impl Delivered {
    /// Says where the files went.
    fn report(&self, report: &mut Report, redactor: &Redactor) {
        let hide = |text: &str| hidden(redactor, text);
        match self {
            Self::Files(left) => {
                for (path, why) in left {
                    let finding = Finding::fail(
                        hide(&format!("not written: {why}")),
                        "what was translated for it is not kept",
                        "run again",
                    );
                    report.push("left", "A file", finding.at(Location::in_file(hide(path))));
                }
            }
            Self::Nothing => {
                report.push(
                    "delivered",
                    "Where it went",
                    Finding::ok("nothing was to be written"),
                );
            }
            Self::Branch { branch, pull } => {
                let what = match pull {
                    Some(url) => format!("committed to `{branch}`, in the pull request {url}"),
                    None => format!("committed to `{branch}`"),
                };
                report.push("delivered", "Where it went", Finding::ok(hide(&what)));
            }
            Self::Undelivered(why) => {
                let finding =
                    Finding::said(Status::Fail, hide(&format!("nothing was committed: {why}")));
                report.push("delivered", "Where it went", finding);
            }
        }
    }
}

#[cfg(test)]
mod tests;
