//! What people said of a message, and what was done to it.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `GET /api/message/comments?locale=&path=&key=` | what was said of a message, the first first |
//! | `POST /api/message/comments` | a comment added, and every comment after it |
//! | `GET /api/message/history?locale=&path=&key=` | what was done to a message: each move and save, by whom and when |
//!
//! Both are kept in the store ([`reef_store::Notes`]), in every truth mode:
//! a layer without a store, as `reef edit` on this machine, keeps neither.
//! Each says who by their id, and by their name where the sign-in knows one.
//! History is kept once the files are written, a save or a move by a person
//! and each translation a job wrote; an event the store then fails to keep
//! is left out, and what was written stands.

use std::sync::Arc;

use lunarlight_clock::Clock as _;

use http::StatusCode;
use lunarlight_moth::{Json, Query};
use lunarlight_moth_auth::SameOrigin;
use lunarlight_problem::Problem;
use lunarlight_store::RecordError;
use reef_engines::project::{Came, Edit, Edited, Reported};
use reef_model::{Key, State};
use reef_store::{Comment, Event, Notes};
use reef_workflow::{Person, Sheet};
use serde::Deserialize;

use crate::api::{language, said, surveyed};
use crate::names::{Called, called};
use crate::server::Store;
use crate::{Asker, Server, problem};

/// What was said of a message.
pub(crate) async fn comments(
    server: Arc<Server>,
    _: Asker,
    query: Query,
) -> Result<Json<Vec<Called<Comment>>>, Problem> {
    let (notes, sheet, key) = placed(&server, &Named::of(&query)).await?;
    let comments = notes.comments(&sheet, &key).await;
    let comments = comments.map_err(|_| problem::unstored())?;
    Ok(Json(called(&server, comments, |said| &said.by).await))
}

/// A comment, on a message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Commented {
    /// The language.
    pub locale: String,
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// What they say.
    pub text: String,
}

/// A comment added by whoever asks, answered with every comment of the
/// message.
pub(crate) async fn comment(
    server: Arc<Server>,
    Asker(person): Asker,
    _: SameOrigin,
    Json(said): Json<Commented>,
) -> Result<(StatusCode, Json<Vec<Called<Comment>>>), Problem> {
    if said.text.trim().is_empty() {
        return Err(problem::unsaid());
    }
    let named = Named {
        locale: said.locale,
        path: said.path,
        key: said.key,
    };
    let (notes, sheet, key) = placed(&server, &named).await?;
    let comment = Comment {
        by: person.id,
        at: server.clock.now(),
        text: said.text,
    };
    let comments = notes.comment(&sheet, &key, comment).await;
    let comments = comments.map_err(|error| match error {
        RecordError::Unsettled(_) => problem::unanswered(),
        _ => problem::unstored(),
    })?;
    let comments = called(&server, comments, |said| &said.by).await;
    Ok((StatusCode::CREATED, Json(comments)))
}

/// What was done to a message.
pub(crate) async fn history(
    server: Arc<Server>,
    _: Asker,
    query: Query,
) -> Result<Json<Vec<Called<Event>>>, Problem> {
    let (notes, sheet, key) = placed(&server, &Named::of(&query)).await?;
    let history = notes.history(&sheet, &key).await;
    let history = history.map_err(|_| problem::unstored())?;
    Ok(Json(called(&server, history, |done| &done.by).await))
}

/// What `person`'s edits came to, kept in the history of each that
/// changed anything: a save where it wrote its text, and else a move, as
/// the edit says it went. Each edit is of the project's language, as
/// `reef.toml` spells it, whatever the request's spelling.
pub(crate) async fn edits(server: &Server, person: &Person, edits: &[Edit], made: &[Edited]) {
    for (edit, made) in edits.iter().zip(made) {
        if let Edited::Written {
            state,
            changed: true,
            wrote,
            ..
        } = made
        {
            let sheet = Sheet {
                path: edit.path.clone(),
                locale: edit.locale.clone(),
            };
            did(server, person, (&sheet, &edit.key), state, *wrote).await;
        }
    }
}

/// That `person` moved the message `key` of `sheet` to `state`, or `wrote`
/// its text, kept in its history: where every change a person makes is
/// kept.
pub(crate) async fn did(
    server: &Server,
    person: &Person,
    (sheet, key): (&Sheet, &Key),
    state: &State,
    wrote: bool,
) {
    let Some(notes) = &server.notes else {
        return;
    };
    let event = Event {
        by: format!("person:{}", person.id),
        at: server.clock.now(),
        state: state.to_string(),
        wrote,
    };
    // What was written stands whatever the store says.
    let _kept = notes.record(sheet, key, event).await;
}

/// What a job wrote, kept in the history of each translation.
pub(crate) async fn translated(server: &Server, reported: &[Reported]) {
    let Some(notes) = &server.notes else {
        return;
    };
    for reported in reported {
        if let Came::Written { engine, state, .. } = &reported.came {
            let sheet = Sheet {
                path: reported.path.clone(),
                locale: reported.locale.clone(),
            };
            let event = Event {
                by: format!("engine:{engine}"),
                at: server.clock.now(),
                state: state.to_string(),
                wrote: true,
            };
            // What was written stands whatever the store says.
            let _kept = notes.record(&sheet, &reported.key, event).await;
        }
    }
}

/// A message named by its language, the path of its catalog and its key.
struct Named {
    locale: String,
    path: String,
    key: String,
}

impl Named {
    fn of(query: &Query) -> Self {
        let asked = |name: &str| {
            query
                .get(name)
                .ok()
                .flatten()
                .unwrap_or_default()
                .to_owned()
        };
        Self {
            locale: asked("locale"),
            path: asked("path"),
            key: asked("key"),
        }
    }
}

/// The store's notes, and the sheet and key of the message `named`, where
/// the server has a store and the project has the message.
async fn placed<'s>(
    server: &'s Server,
    named: &Named,
) -> Result<(&'s Notes<Store>, Sheet, Key), Problem> {
    let notes = server.notes.as_ref().ok_or(problem::storeless())?;
    let locale = language(server, &named.locale)?;
    let survey = surveyed(server, &locale).await?;
    let project = &survey.project;
    let unknown = problem::unknown(&named.path, &named.key);
    let mut targets = project.targets.iter();
    let target = targets.find(|target| target.path == named.path);
    let source = target.and_then(|target| project.sources.get(target.source));
    let entries = source
        .into_iter()
        .flat_map(|source| &source.catalog.entries);
    let mut entries = entries.filter(|entry| said(entry));
    let entry = entries.find(|entry| entry.key.as_str() == named.key);
    let key = entry.ok_or(unknown)?.key.clone();
    let sheet = Sheet {
        path: named.path.clone(),
        locale,
    };
    Ok((notes, sheet, key))
}

#[cfg(test)]
mod tests;
