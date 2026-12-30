//! One message, as the editor shows it to whoever translates it.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `GET /api/message?locale=&path=&key=` | a message: its source, its translation, where it stands and may be moved to, its version and what the checks say |
//! | `POST /api/message/check` | what the checks say of a translation before it is saved, with nothing written |
//!
//! A translation is checked by the rules a save of it is held to
//! ([`reef_checks::message`]), so what is said as a person types is what
//! would be said as they save.

use std::sync::Arc;

use lunarlight_moth::{Json, Query};
use lunarlight_moth_auth::SameOrigin;
use lunarlight_problem::Problem;
use reef_checks::{Guides, Original, Said, Source, Target};
use reef_engines::project::{self, Survey};
use reef_model::{Entry, Fingerprint, Locale, Role, State};
use reef_workflow::{Flow, Person, Standing};
use serde::{Deserialize, Serialize};

use crate::api::{CONFLICT, Found, Text, found, language, said, texts};
use crate::truth::{self, Reading};
use crate::{Asker, Server, problem};

/// A message as the editor shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// Its source, each text by its condition.
    pub source: Vec<Text>,
    /// Its translation, where it has one.
    pub translation: Option<Vec<Text>>,
    /// The conditions a translation needs a text for: the source's, with the
    /// plural categories of the language translated into.
    pub asked: Vec<String>,
    /// Where it stands: a state of the workflow, or `conflict`.
    pub state: String,
    /// The states whoever asks may move its translation to, in the
    /// workflow's order.
    pub moves: Vec<String>,
    /// Whether whoever asks may write its translation.
    pub writable: bool,
    /// What it is now, for an edit to name as what it saw.
    pub version: String,
    /// What the checks say of its translation.
    pub problems: Vec<Found>,
}

/// A message of the project, with all it is judged by.
struct Placed<'s> {
    target: &'s Target,
    source: &'s Source,
    entry: &'s Entry,
    existing: Option<&'s Entry>,
    standing: Standing,
    /// Whether its record reads and is in no conflict: what an edit of it
    /// asks first.
    settled: bool,
    /// Whether it is in conflict.
    apart: bool,
    guides: Guides<'s>,
}

impl<'s> Placed<'s> {
    /// The message `key` of the catalog at `path` in `locale`, as `survey`
    /// read it.
    fn of(
        reading: &Reading<'_>,
        survey: &'s Survey,
        locale: &Locale,
        (path, key): (&str, &str),
    ) -> Result<Self, Problem> {
        let project = &survey.project;
        let unknown = || problem::unknown(path, key);
        let kept = survey.standings.iter().zip(&survey.conflicts);
        let mut targets = project.targets.iter().zip(kept);
        let placed = targets.find(|(target, _)| target.path == path);
        let (target, (standings, conflicts)) = placed.ok_or_else(unknown)?;
        let source = project.sources.get(target.source).ok_or_else(unknown)?;
        let mut entries = source.catalog.entries.iter().filter(|entry| said(entry));
        let entry = entries.find(|entry| entry.key.as_str() == key);
        let entry = entry.ok_or_else(unknown)?;
        let mut translated = target.catalog.entries.iter();
        let standing = standings
            .as_ref()
            .and_then(|standings| standings.get(&entry.key));
        let apart =
            conflicts.iter().any(|one| *one.key() == entry.key) || reading.apart(path, &entry.key);
        Ok(Self {
            target,
            source,
            entry,
            existing: translated.find(|has| has.key == entry.key),
            standing: standing.cloned().unwrap_or_else(Standing::missing),
            settled: standings.is_some() && !apart,
            apart,
            guides: Guides {
                glossary: project.glossary.as_ref(),
                style: project.styles.get(locale),
            },
        })
    }

    /// The message as a translation of it into `locale` is held to it.
    fn original(&self, locale: &Locale) -> Original {
        let limit = self.target.limits.get(&self.entry.key).copied();
        Original::of(&self.entry.message, self.source.format, locale, limit)
    }

    /// What `person` may do with its translation into `locale`: the states
    /// they may move it to, and whether they may write it.
    fn open(&self, server: &Server, person: &Person, locale: &Locale) -> (Vec<String>, bool) {
        if !self.settled {
            return (Vec::new(), false);
        }
        let flow = Flow::of(&server.config, locale);
        let (actor, standing) = (person.actor(locale), &self.standing);
        let moves = flow.moves(standing, &actor).into_iter();
        let moves = moves.filter(|state| self.existing.is_some() && **state != standing.state);
        // Whether they may is asked of no text in particular: the workflow
        // looks at who writes, and at where the translation stands.
        let fingerprint = Fingerprint::of(self.entry);
        let written = (&fingerprint, &fingerprint);
        let now = server.clock.now();
        let writes = flow.write(standing, None, &actor, written, now);
        (moves.map(State::to_string).collect(), writes.is_ok())
    }
}

/// The message `key` of the catalog at `path` in `locale`.
pub(crate) async fn message(
    server: Arc<Server>,
    Asker(person): Asker,
    query: Query,
) -> Result<Json<Shown>, Problem> {
    let asked = |name: &str| {
        query
            .get(name)
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_owned()
    };
    let (path, key) = (asked("path"), asked("key"));
    let locale = language(&server, &asked("locale"))?;
    let config = truth::settings(&server, server.config.clone());
    let reading = Reading::read(&server, &config, &locale).await?;
    let survey = reading.survey(&locale).await?;
    let placed = Placed::of(&reading, &survey, &locale, (&path, &key))?;
    let original = placed.original(&locale);
    let existing = placed.existing.map(reef_checks::said);
    let problems = existing.as_ref().map_or_else(Vec::new, |texts| {
        reef_checks::message(&original, texts, placed.guides, &server.config)
    });
    let (moves, writable) = placed.open(&server, &person, &locale);
    let (entry, standing) = (placed.entry, &placed.standing);
    Ok(Json(Shown {
        path: placed.target.path.clone(),
        key: entry.key.to_string(),
        source: texts(&reef_checks::said(entry)),
        translation: existing.as_deref().map(texts),
        asked: original.expected(),
        state: if placed.apart {
            CONFLICT.to_owned()
        } else {
            standing.state.to_string()
        },
        moves,
        writable,
        version: project::version(entry, placed.existing, standing),
        problems: found(&problems),
    }))
}

/// A translation to check: what a save of it says, without the version it
/// saw and where it moves, which a check asks nothing of.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Drafted {
    /// The language.
    pub locale: String,
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// Its texts, each by its condition.
    pub texts: Vec<Text>,
}

/// What the checks say of a translation nobody saved yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Checked {
    /// What they found, warnings included.
    pub problems: Vec<Found>,
}

/// What the checks say of a translation a person is writing: what a save of
/// it would be held to, and nothing written. It is a translator's to ask, as
/// a suggestion is.
pub(crate) async fn check(
    server: Arc<Server>,
    Asker(person): Asker,
    _: SameOrigin,
    Json(drafted): Json<Drafted>,
) -> Result<Json<Checked>, Problem> {
    let locale = language(&server, &drafted.locale)?;
    if !server.holds(&person, &locale, Role::TRANSLATOR) {
        return Err(problem::unchecked(&locale));
    }
    let config = truth::settings(&server, server.config.clone());
    let reading = Reading::read(&server, &config, &locale).await?;
    let survey = reading.survey(&locale).await?;
    let placed = Placed::of(&reading, &survey, &locale, (&drafted.path, &drafted.key))?;
    let texts = drafted.texts.iter();
    let texts: Vec<Said> = texts
        .map(|text| Said::new(&text.when, &text.text))
        .collect();
    let original = placed.original(&locale);
    let problems = reef_checks::message(&original, &texts, placed.guides, &server.config);
    Ok(Json(Checked {
        problems: found(&problems),
    }))
}

#[cfg(test)]
mod tests;
