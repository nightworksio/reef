//! `show`: one key, and everything known of it.

use std::collections::BTreeMap;

use reef_checks::{Guides, Source, Target};
use reef_engines::project::{self, Asked, Project, Survey};
use reef_model::{ContextLevel, Entry, Key, State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Reef;
use crate::answer::{Answer, Answered, Found, Words, found, notes, texts};
use crate::code::places;
use crate::reef::unread;
use crate::truth::Reading;

/// The most languages the glossary's terms and the memory's matches are told
/// for.
const TOLD: usize = 5;

/// The most catalogs that have the key, of which each is shown.
const CATALOGS: usize = 5;

/// Where a key stands that two branches moved apart, or that the files and the
/// store each changed.
const CONFLICT: &str = "conflict";

/// What `show` is asked.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Show {
    key: String,
    catalog: Option<String>,
    #[serde(default)]
    locales: Vec<String>,
}

/// What is told of the translation at a path into a language: the glossary's
/// terms, and the memory's matches.
type Told = BTreeMap<(String, String), (Value, Value)>;

impl Reef {
    pub(crate) async fn show(&self, asked: Show) -> Answered {
        let locales = self.languages(&asked.locales)?;
        let reading = self.reading(Some(&locales)).await?;
        let survey = self.read(&reading, Some(locales.clone())).await?;
        let key = Key::new(asked.key);
        let sources = survey.project.sources.iter().enumerate();
        let catalog = asked.catalog.as_ref();
        let having = sources.filter_map(|(at, source)| {
            let mut entries = source.catalog.entries.iter();
            let entry = entries.find(|entry| entry.key == key)?;
            catalog
                .is_none_or(|catalog| *catalog == source.path)
                .then_some((at, source, entry))
        });
        let having: Vec<_> = having.take(CATALOGS).collect();
        if having.is_empty() {
            let passed = survey.project.passed.iter();
            let passed = passed.map(|note| (note.path.as_str(), note.what.as_str()));
            return Err(Answer::refused(
                "no_such_key",
                "No catalog has that key in the source language, or not the one named. Find it \
                 with `search`.",
                json!({ "unread": notes(passed) }),
            ));
        }
        let every = if locales.is_empty() {
            self.config.project.locales.len()
        } else {
            locales.len()
        };
        let told = if every <= TOLD {
            self.told(&reading, &survey, &key).await?
        } else {
            Told::new()
        };
        let shown = having.iter().map(|(at, source, entry)| {
            json!({
                "catalog": source.path,
                "source": texts(entry),
                "description": entry.description.as_deref().map(crate::answer::short),
                "translations": self.translations((&reading, &survey), (*at, source, entry), &told),
            })
        });
        let shown: Vec<Value> = shown.collect();
        let (index, _) = self.scanned(&reading.paths).await;
        let (named, uses) = places(&index, &key);
        let mut words =
            Words::new("The key, where each of its translations stands, and").and(if uses == 0 {
                "no place in the code that a scan finds using it."
            } else {
                "where the code uses it."
            });
        if uses > named.len() {
            words = words.and("Not every place is named: `uses` says how many there are.");
        }
        let data = json!({
            "key": key.as_str(),
            "catalogs": shown,
            "used": named,
            "uses": uses,
        });
        Ok(Answer::new(words, data))
    }

    /// Each translation of a message as `survey` read it of `reading`, with what is `told`
    /// of it: the message's entry in its source, which is the survey's at
    /// this place.
    fn translations(
        &self,
        (reading, survey): (&Reading<'_>, &Survey),
        (at, source, entry): (usize, &Source, &Entry),
        told: &Told,
    ) -> Vec<Value> {
        let project = &survey.project;
        let kept = survey.standings.iter().zip(&survey.conflicts);
        let targets = project.targets.iter().zip(kept);
        let targets = targets.filter(|(target, _)| target.source == at);
        targets
            .map(|(target, (standings, conflicts))| {
                let mut entries = target.catalog.entries.iter();
                let has = entries.find(|has| has.key == entry.key);
                let waits = (target.path.clone(), entry.key.clone());
                let waits = reading.apart.contains(&waits);
                let standing = standings.as_ref().map(|standings| {
                    if waits || conflicts.iter().any(|one| *one.key() == entry.key) {
                        return CONFLICT;
                    }
                    standings
                        .get(&entry.key)
                        .map_or(State::MISSING, |standing| standing.state.as_str())
                });
                let locale = target.catalog.locale.to_string();
                let of = (target.path.clone(), locale.clone());
                let (glossary, memory) = told.get(&of).cloned().unwrap_or_default();
                let problems = |has| self.problems(project, target, (source, entry, has));
                json!({
                    "locale": locale,
                    "path": target.path,
                    // Nothing where the record of it does not read.
                    "stands": standing,
                    "text": has.map(texts),
                    "found": has.map(problems),
                    "glossary": glossary,
                    "memory": memory,
                })
            })
            .collect()
    }

    /// What the checks say of `has`, the translation in `target` of `entry`,
    /// which is of `source`.
    fn problems(
        &self,
        project: &reef_checks::Project,
        target: &Target,
        (source, entry, has): (&Source, &Entry, &Entry),
    ) -> Vec<Found> {
        let locale = &target.catalog.locale;
        let original = source.original(entry, target);
        let guides = Guides {
            glossary: project.glossary.as_ref(),
            style: project.styles.get(locale),
        };
        let said = reef_checks::said(has);
        let problems = reef_checks::message(&original, &said, guides, &self.config);
        found(&problems)
    }

    /// What the glossary and the memory have for `key` in each language of
    /// `survey`, as an engine is told it, and no engine asked.
    async fn told(
        &self,
        reading: &Reading<'_>,
        survey: &Survey,
        key: &Key,
    ) -> Result<Told, Answer> {
        let targets = survey.project.targets.iter();
        let asked = Asked {
            engine: Some("human".to_owned()),
            level: Some(ContextLevel::Memory),
            messages: targets
                .map(|target| (target.path.clone(), key.clone()))
                .collect(),
            ..Asked::default()
        };
        // Neither names what the project does not have.
        let config = asked.narrow(&self.config).unwrap_or(self.config.clone());
        let project = Project {
            config: &config,
            ..self.project(reading)
        };
        let (instead, withheld) = (&reading.instead, &self.withheld);
        let plan = project::plan_over(&project, instead, &asked, withheld, &self.clock).await;
        let plan = plan.map_err(|why| unread(&why))?;
        let told = plan.asking().zip(plan.jobs()).map(|(asking, job)| {
            let shown = job.shown().unwrap_or(job.message());
            let told = (json!(shown.glossary), json!(shown.memory));
            ((asking.path.to_owned(), asking.locale.to_string()), told)
        });
        Ok(told.collect())
    }
}

#[cfg(test)]
mod tests;
