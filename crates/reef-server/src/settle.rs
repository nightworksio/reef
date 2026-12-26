//! A conflict of where a translation stands, settled by a reviewer.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `POST /api/conflicts/settle` | the standing a reviewer chose for a key in conflict, written to its record |
//!
//! A key two branches moved apart is kept twice in its record, and takes
//! one of the standings it was given, as it was given. A file that says
//! another state than its record has the record follow the file, the
//! choice made by whoever settles it: the record's state is written back
//! into the file by a move in Reef, once they agree. The write is
//! conditional on the record they saw, so a key that moved since is not
//! written over.

use std::sync::Arc;

use lunarlight_clock::Clock as _;
use lunarlight_moth::Json;
use lunarlight_moth_auth::SameOrigin;
use lunarlight_problem::Problem;
use reef_model::{Locale, Role, State};
use reef_workflow::{By, Change, Conflict, Ledger as _, LedgerError, Person, Sheet, Sidecars};
use serde::{Deserialize, Serialize};

use crate::api::{language, surveyed};
use crate::{Asker, Server, problem};

/// A conflict settled.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Settle {
    /// The language.
    pub locale: String,
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The state it stands in from now.
    pub state: String,
}

/// Where a key in conflict stands now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Settled {
    /// The state.
    pub state: String,
}

/// The conflict of the key a reviewer names, settled as they chose.
pub(crate) async fn settle(
    server: Arc<Server>,
    Asker(person): Asker,
    _: SameOrigin,
    Json(asked): Json<Settle>,
) -> Result<Json<Settled>, Problem> {
    let locale = language(&server, &asked.locale)?;
    reviewer(&server, &person, &locale)?;
    let survey = surveyed(&server, &locale).await?;
    let targets = survey.project.targets.iter().zip(&survey.conflicts);
    let mut found = targets.filter(|(target, _)| target.path == asked.path);
    let conflicts = found.next().map(|(_, conflicts)| conflicts.as_slice());
    let mut conflicts = conflicts.unwrap_or_default().iter();
    let conflict = conflicts.find(|conflict| conflict.key().as_str() == asked.key);
    let conflict = conflict.ok_or(problem::unconflicted(&asked.path, &asked.key))?;
    let by = By::Person(person.id.clone());
    let change = chosen(conflict, &State::new(&asked.state), by, &server)?;
    let sheet = Sheet {
        path: asked.path.clone(),
        locale,
    };
    let sidecars = Sidecars::new(server.config.states.dir.clone(), &server.files);
    let _writing = server.writing.0.lock().await;
    let written = sidecars.write(&sheet, std::slice::from_ref(&change)).await;
    match written {
        Ok(()) => Ok(Json(Settled { state: asked.state })),
        Err(LedgerError::Stale(_)) => Err(problem::resettled(&asked.key)),
        Err(_) => Err(problem::unrecorded(&asked.path)),
    }
}

/// That `person` holds a role in `locale` that includes a reviewer's.
fn reviewer(server: &Server, person: &Person, locale: &Locale) -> Result<(), Problem> {
    let workflow = server.config.workflow.get(locale);
    let reviewer = Role::new(Role::REVIEWER);
    let held = person.roles.of(locale);
    if held.iter().any(|role| workflow.holds(role, &reviewer)) {
        Ok(())
    } else {
        Err(problem::unreviewed(locale))
    }
}

/// The change that settles `conflict` in `state`, chosen `by` someone.
fn chosen(conflict: &Conflict, state: &State, by: By, server: &Server) -> Result<Change, Problem> {
    let key = conflict.key().clone();
    match conflict {
        Conflict::Twice { kept, .. } => {
            let given = kept.iter().find(|kept| kept.state == *state);
            let states: Vec<String> = kept.iter().map(|kept| kept.state.to_string()).collect();
            let given = given.ok_or(problem::unchosen(&key, state, &states, ""))?;
            Ok(Change {
                key,
                was: kept.clone(),
                now: Some(given.clone()),
            })
        }
        Conflict::Disagree { kept, file, .. } if file == state => Ok(Change {
            key,
            was: vec![kept.clone()],
            now: Some(reef_workflow::Standing {
                state: file.clone(),
                author: kept.kept_author(Some(&by)),
                by: Some(by),
                at: Some(server.clock.now()),
                ..kept.clone()
            }),
        }),
        Conflict::Disagree { kept, file, .. } => {
            let states = vec![file.to_string()];
            let back = if kept.state == *state {
                "; to keep the record's, choose the file's and move it back in Reef"
            } else {
                ""
            };
            Err(problem::unchosen(&key, state, &states, back))
        }
    }
}

#[cfg(test)]
mod tests;
