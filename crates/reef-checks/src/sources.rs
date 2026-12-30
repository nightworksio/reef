//! What of a project has no source: a `[[catalog]]` that leads to no file of
//! the source language, and a translated file whose source file is missing.
//!
//! A translation is read beside its source, so neither is read at all. Each is
//! said, or a mistake in a `path` would pass for a project with nothing wrong.

use std::collections::{BTreeMap, BTreeSet};

use lunarlight_doctor::{Finding, Report, Status};
use reef_config::Config;
use reef_formats::{Place, places};
use reef_model::{Locale, Project};

use crate::report::SOURCE;

/// The most files a finding names.
const NAMED: usize = 10;

/// What of a project has no source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unsourced {
    /// Each `[[catalog]]` that leads to no file of the source language, in the
    /// order of `reef.toml`.
    pub catalogs: Vec<Sourceless>,
    /// Each translated file of another catalog that has no file of the source
    /// language beside it, by its path, and its language.
    pub files: BTreeMap<String, Locale>,
}

/// A `[[catalog]]` that leads to no file of the source language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sourceless {
    /// Which it is.
    pub catalog: usize,
    /// The translated files it leads to.
    pub files: Vec<String>,
}

impl Unsourced {
    /// What of the project `config` configures has no source among the files at
    /// `paths`, which are named from its root with `/` between the parts.
    #[must_use]
    pub fn of(config: &Config, paths: &[String]) -> Self {
        let project = &config.project;
        // A file that two catalogs lead to is of one of them. The other leads
        // to a source all the same.
        let alone = Project {
            catalogs: Vec::new(),
            ..project.clone()
        };
        let source = project.source.canonical();
        let is_source = |place: &Place| place.locale.canonical() == source;
        let mut found = Self::default();
        for (catalog, files) in project.catalogs.iter().enumerate() {
            let sources = places(&alone, files, paths);
            let sources: BTreeSet<&[String]> = sources
                .iter()
                .filter(|place| is_source(place))
                .map(Place::open)
                .collect();
            let translated = places(project, files, paths).into_iter();
            let translated = translated.filter(|place| !is_source(place));
            if sources.is_empty() {
                let files = translated.map(|place| place.path).collect();
                found.catalogs.push(Sourceless { catalog, files });
            } else {
                let strays = translated.filter(|place| !sources.contains(place.open()));
                let strays = strays.map(|place| (place.path, place.locale));
                found.files.extend(strays);
            }
        }
        found
    }
}

impl Sourceless {
    /// What there is to say of it, in the project `config` configures.
    #[must_use]
    pub fn said(&self, config: &Config) -> String {
        let source = &config.project.source;
        let catalog = config.project.catalogs.get(self.catalog);
        let path = catalog.map_or("", |files| files.path.as_str());
        let mut said = match catalog.and_then(|files| files.source.as_ref()) {
            Some(own) => format!(
                "neither `{path}` nor its `source`, `{own}`, leads to a file in `{source}`, the \
                 source language"
            ),
            None => format!("`{path}` leads to no file in `{source}`, the source language"),
        };
        let named = self.files.iter().take(NAMED);
        let named: Vec<String> = named.map(|path| format!("`{path}`")).collect();
        if !named.is_empty() {
            let rest = self.files.len().saturating_sub(NAMED);
            let rest = if rest == 0 {
                String::new()
            } else {
                format!(", and {rest} more")
            };
            said.push_str("; translated without one: ");
            said.push_str(&named.join(", "));
            said.push_str(&rest);
        }
        said
    }

    /// The failure it is, at its line in `reef.toml`.
    pub(crate) fn finding(&self, config: &Config) -> Finding {
        Finding::said(Status::Fail, self.said(config))
            .with_means(SOURCE.means)
            .with_todo(SOURCE.todo)
            .at(config.catalog_at(self.catalog))
    }
}

/// Adds to `report` whether each `[[catalog]]` of `config` leads to a file of
/// the source language among those at `paths`: what `reef doctor` says of it,
/// and [`check`](crate::check) says too.
pub fn sourced(config: &Config, paths: &[String], report: &mut Report) {
    if config.project.catalogs.is_empty() {
        return;
    }
    let unsourced = Unsourced::of(config, paths);
    for sourceless in &unsourced.catalogs {
        report.push(SOURCE.code, SOURCE.title, sourceless.finding(config));
    }
    if unsourced.catalogs.is_empty() {
        let source = &config.project.source;
        let said = format!("every `[[catalog]]` leads to files in `{source}`");
        report.push(SOURCE.code, "The catalogs", Finding::ok(said));
    }
}

#[cfg(test)]
mod tests;
