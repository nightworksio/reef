//! A conflict of where a translation stands, settled by a reviewer.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `GET /api/conflicts?locale=` | the keys in conflict, each with what it may be settled as |
//! | `POST /api/conflicts/settle` | the choice a reviewer made for a key in conflict, written to its record |
//!
//! Whoever settles names one of the choices the conflicts list, by its id:
//! a hash of the conflict, its source, the text in its catalog and the
//! choice, so that one made of what is no longer there is no choice. What it
//! comes to is the workflow's to say ([`Flow::settle`]): settling is no way
//! around the roles, nor around a move that needs someone else. It is kept
//! in the message's history as any move is.

use std::sync::Arc;

use lunarlight_clock::{Clock as _, Timestamp};
use lunarlight_crypto::{Framing, Parts};
use lunarlight_moth::{Json, Query};
use lunarlight_moth_auth::SameOrigin;
use lunarlight_problem::Problem;
use reef_engines::project::Survey;
use reef_model::{Fingerprint, Locale, Role};
use reef_workflow::{
    Change, Choice, Conflict, Flow, Ledger as _, LedgerError, Person, Sheet, Sidecars, Standing,
    kept_text,
};
use serde::{Deserialize, Serialize};

use crate::api::{language, surveyed};
use crate::names::{name, names};
use crate::{Asker, Server, notes, problem};

/// A key in conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conflicted {
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// What is in conflict.
    pub what: String,
    /// What it may be settled as.
    pub choices: Vec<Offered>,
}

/// One way to settle a conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offered {
    /// What a request to settle it names.
    pub id: String,
    /// The state it names.
    pub state: String,
    /// Who made the move, where a record says.
    pub by: Option<String>,
    /// What they are called, where that is another than their id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// When.
    pub at: Option<Timestamp>,
    /// Whether it is what the catalog's own file says, which no record does.
    pub file: bool,
    /// Whether it is of the text in the catalog now. One that is not puts
    /// that text where a new translation stands, and not in the state named.
    pub current: bool,
}

/// The keys of `locale` in conflict.
pub(crate) async fn conflicts(
    server: Arc<Server>,
    _: Asker,
    query: Query,
) -> Result<Json<Vec<Conflicted>>, Problem> {
    let tag = query.get("locale").ok().flatten().unwrap_or_default();
    let locale = language(&server, tag)?;
    let survey = surveyed(&server, &locale).await?;
    let mut listed: Vec<_> = Found::all(&survey).map(|found| found.listed()).collect();
    let choices = listed.iter().flat_map(|listed| &listed.choices);
    let names = names(&server, choices.filter_map(|choice| choice.by.as_deref())).await;
    let choices = listed.iter_mut().flat_map(|listed| &mut listed.choices);
    for choice in choices {
        let by = choice.by.as_deref();
        choice.name = by.and_then(|by| name(&names, by));
    }
    Ok(Json(listed))
}

/// A conflict as it was found, with what its catalog and its source say.
struct Found<'s> {
    path: &'s str,
    conflict: &'s Conflict,
    source: Option<Fingerprint>,
    text: Option<Fingerprint>,
}

impl<'s> Found<'s> {
    /// Every conflict of `survey`.
    fn all(survey: &'s Survey) -> impl Iterator<Item = Self> {
        let project = &survey.project;
        let targets = project.targets.iter().zip(&survey.conflicts);
        targets.flat_map(|(target, conflicts)| {
            conflicts.iter().map(|conflict| {
                let key = conflict.key();
                let source = project.sources.get(target.source);
                let mut sources = source.into_iter().flat_map(|read| &read.catalog.entries);
                let mut entries = target.catalog.entries.iter();
                Self {
                    path: &target.path,
                    conflict,
                    source: sources.find(|entry| entry.key == *key).map(Fingerprint::of),
                    text: entries.find(|entry| entry.key == *key).and_then(kept_text),
                }
            })
        })
    }

    /// The conflict as the API lists it.
    fn listed(&self) -> Conflicted {
        let choices = self.conflict.choices();
        let choices = choices.iter().map(|choice| {
            let given = match choice {
                Choice::Given { given, .. } => Some(*given),
                Choice::File { .. } => None,
            };
            Offered {
                id: self.id(choice),
                state: choice.state().to_string(),
                by: given.and_then(|given| given.by.as_ref().map(ToString::to_string)),
                name: None,
                at: given.and_then(|given| given.at),
                file: given.is_none(),
                current: given.is_none_or(|given| self.text.is_some() && given.text == self.text),
            }
        });
        Conflicted {
            path: self.path.to_owned(),
            key: self.conflict.key().to_string(),
            what: self.conflict.to_string(),
            choices: choices.collect(),
        }
    }

    /// What names `choice` of this conflict, as long as the conflict, its
    /// source and its text are what they are.
    fn id(&self, choice: &Choice<'_>) -> String {
        let said = |print: Option<&Fingerprint>| print.map(ToString::to_string).unwrap_or_default();
        let mut parts = Parts::new(Framing::LittleEndian, "reef/conflict/1");
        parts.push(said(self.source.as_ref()));
        parts.push(said(self.text.as_ref()));
        let mut standing = |kept: &Standing| {
            let by = [&kept.by, &kept.author];
            let [by, author] = by.map(|by| by.as_ref().map(ToString::to_string));
            parts.push(kept.state.as_str());
            parts.push(said(kept.fingerprint.as_ref()));
            parts.push(by.unwrap_or_default());
            parts.push(author.unwrap_or_default());
            parts.push(said(kept.text.as_ref()));
            parts.push(kept.at.map(|at| at.to_string()).unwrap_or_default());
        };
        match choice {
            Choice::Given { kept, given } => {
                kept.iter().for_each(&mut standing);
                standing(given);
            }
            Choice::File { kept, file } => {
                standing(kept);
                parts.push(file.as_str());
            }
        }
        parts.digest().half_hex()
    }
}

/// A conflict to settle.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Settle {
    /// The language.
    pub locale: String,
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The id of the choice made, as the conflicts list it.
    pub choice: String,
}

/// Where a key that was in conflict stands now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Settled {
    /// The state: the one chosen, or where a new translation stands for a
    /// choice that was of another text.
    pub state: String,
}

/// The conflict of the key a reviewer names, settled as they chose, read
/// and written under the lock edits are.
pub(crate) async fn settle(
    server: Arc<Server>,
    Asker(person): Asker,
    _: SameOrigin,
    Json(asked): Json<Settle>,
) -> Result<Json<Settled>, Problem> {
    let locale = language(&server, &asked.locale)?;
    reviewer(&server, &person, &locale)?;
    let _writing = server.writing.0.lock().await;
    let survey = surveyed(&server, &locale).await?;
    let mut found = Found::all(&survey);
    let found = found
        .find(|found| found.path == asked.path && found.conflict.key().as_str() == asked.key)
        .ok_or_else(|| problem::unconflicted(&asked.path, &asked.key))?;
    let choices = found.conflict.choices();
    let mut chosen = choices
        .iter()
        .filter(|choice| found.id(choice) == asked.choice);
    let chosen = chosen
        .next()
        .ok_or_else(|| problem::resettled(&asked.key))?;
    let now = Flow::of(&server.config, &locale)
        .settle(
            chosen,
            &person.actor(&locale),
            (found.source.as_ref(), found.text.as_ref()),
            server.clock.now(),
        )
        .map_err(|refusal| problem::unsettled(&asked.key, &refusal))?;
    let key = found.conflict.key().clone();
    let was = match found.conflict {
        Conflict::Twice { kept, .. } => kept.clone(),
        Conflict::Disagree { kept, .. } => vec![kept.clone()],
    };
    let state = now.state.clone();
    let change = Change {
        key: key.clone(),
        was,
        now: Some(now),
    };
    let sheet = Sheet {
        path: asked.path,
        locale,
    };
    let sidecars = Sidecars::new(server.config.states.dir.clone(), &server.files);
    match sidecars.write(&sheet, &[change]).await {
        Ok(()) => {
            notes::did(&server, &person, (&sheet, &key), &state, false).await;
            Ok(Json(Settled {
                state: state.to_string(),
            }))
        }
        Err(LedgerError::Stale(_)) => Err(problem::resettled(&asked.key)),
        Err(_) => Err(problem::unrecorded(&sheet.path)),
    }
}

/// That `person` holds a role in `locale` that includes a reviewer's.
fn reviewer(server: &Server, person: &Person, locale: &Locale) -> Result<(), Problem> {
    if server.holds(person, locale, Role::REVIEWER) {
        Ok(())
    } else {
        Err(problem::unreviewed(locale))
    }
}

#[cfg(test)]
mod tests;
