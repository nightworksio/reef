//! `check`: the project held to its checks, as `reef check` holds it.

use std::collections::BTreeSet;

use lunarlight_doctor::{Checked, Status};
use reef_checks::{Usages, explained};
use reef_model::{Catalog, Key};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Reef;
use crate::answer::{Answer, Answered, Words, short};
use crate::code::used;
use crate::reef::{keys, unknown};
use crate::search::page;

/// What `check` is asked.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Check {
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    locales: Vec<String>,
    code: Option<String>,
    #[serde(default)]
    from: usize,
    #[serde(default = "page")]
    most: usize,
}

impl Reef {
    pub(crate) async fn check(&self, asked: Check) -> Answered {
        let locales = self.languages(&asked.locales)?;
        let reading = self.reading(Some(&locales)).await?;
        let mut survey = self.read(&reading, Some(locales)).await?;
        let keys = keys(asked.keys);
        let mut usages = self.usages(&reading.paths, &survey.project).await;
        let unknown = json!(unknown(&survey, &keys));
        let project = &mut survey.project;
        if !keys.is_empty() {
            narrow(project, &keys);
            if let Usages::Scanned(used) = &mut usages {
                let asked = |one: &reef_checks::Unknown| keys.contains(&Key::new(one.key.as_str()));
                used.unknown.retain(asked);
                // A text of the code is of no key.
                used.hardcoded.clear();
            }
        }
        let report = reef_checks::check(project, &self.config, &usages);
        let code = asked.code.as_deref();
        let checks = report.checks().iter();
        let checks = checks.filter(|checked| code.is_none_or(|code| checked.id() == code));
        let (failed, rest): (Vec<_>, Vec<_>) = checks
            .filter(|checked| checked.finding().status() != Status::Ok)
            .partition(|checked| checked.finding().status() == Status::Fail);
        let (fails, count) = (failed.len(), failed.len().saturating_add(rest.len()));
        let page = failed.into_iter().chain(rest);
        let page: Vec<Value> = page
            .skip(asked.from)
            .take(asked.most)
            .map(finding)
            .collect();
        let next = asked.from.saturating_add(page.len());
        let next = (next < count).then_some(next);
        let mut words = if fails > 0 {
            Words::count(fails, "failure keeps this", "failures keep this")
                .and("from passing the project's gate.")
        } else {
            Words::new("Nothing here keeps the project from passing its gate.")
        };
        if count > fails {
            words = words.and("What does not fail is worth a look.");
        }
        if next.is_some() {
            words = words.and("These are not all: call it again with `from` set to `next`.");
        }
        let about = code.and_then(|code| explained().find(|about| about.code == code));
        let about = about.map(|about| {
            json!({
                "code": about.code,
                "title": about.title,
                "means": about.means,
                "todo": about.todo,
            })
        });
        let data = json!({
            "fails": fails,
            "found": count,
            "findings": page,
            "next": next,
            "about": about,
            "unknown_keys": unknown,
        });
        Ok(Answer::new(words, data))
    }

    /// What the code uses of what `project` has, asks for beside it and shows
    /// without it, where that is checked.
    async fn usages(&self, paths: &[String], project: &reef_checks::Project) -> Usages {
        if let Some(unread) = Usages::unread(&self.config) {
            return unread;
        }
        let (index, _) = self.scanned(paths).await;
        Usages::Scanned(used(&index, project))
    }
}

/// `project` with nothing but `keys` in its catalogs.
fn narrow(project: &mut reef_checks::Project, keys: &BTreeSet<Key>) {
    let only = |catalog: &mut Catalog| {
        catalog.entries.retain(|entry| keys.contains(&entry.key));
    };
    for source in &mut project.sources {
        only(&mut source.catalog);
    }
    for target in &mut project.targets {
        only(&mut target.catalog);
    }
    // A file without a source is of no key that was asked for.
    project.unsourced.files.clear();
}

/// A finding of the report, as an answer holds it.
fn finding(checked: &Checked) -> Value {
    let finding = checked.finding();
    json!({
        "code": checked.id(),
        "status": finding.status().as_str(),
        "what": short(finding.what()),
        "means": finding.means(),
        "todo": finding.todo(),
        "path": finding.location().map(lunarlight_doctor::Location::file),
    })
}

#[cfg(test)]
mod tests;
