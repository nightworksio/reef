//! The API the editor asks of a project.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `GET /api/project` | the source language, and each language with its workflow's states, each with the way it is written and what whoever asks may do in it |
//! | `GET /api/queue?locale=&state=` | each message of a language, where it stands, and the records that do not read or are in conflict |
//! | `GET /api/message?locale=&path=&key=` | a message: its source, its translation, where it stands and may be moved to, its version and what the checks say ([`message`]) |
//! | `PUT /api/message` | a person's translation, held to the checks before it is written |
//! | `POST /api/message/move` | a translation moved, as the workflow lets them |
//! | `POST /api/message/check` | what the checks say of a translation before it is saved ([`message`]) |
//! | `GET /api/message/context?locale=&path=&key=` | the glossary's terms in a message, the memory's matches and where the code uses it ([`assist`]) |
//! | `POST /api/message/suggest` | an engine's translation, held to the checks and written nowhere ([`assist`]) |
//! | `POST /api/translate` | messages translated again, by a job ([`assist`]) |
//! | `GET /api/message/comments?locale=&path=&key=` | what was said of a message ([`notes`]) |
//! | `POST /api/message/comments` | a comment added ([`notes`]) |
//! | `GET /api/message/history?locale=&path=&key=` | what was done to a message ([`notes`]) |
//! | `POST /api/bulk` | many messages approved, or marked outdated |
//! | `GET /api/conflicts?locale=` | the keys in conflict, each with what it may be settled as ([`settle`]) |
//! | `POST /api/conflicts/settle` | a conflict settled by a reviewer ([`settle`]) |
//! | `POST /hooks/github` | a push, its run queued |
//!
//! Every route but the hook takes [`Asker`]: a request nothing admitted is
//! refused. Every route that changes anything takes `SameOrigin`: one sent
//! from a page of another site is refused.

use std::error::Error;
use std::sync::Arc;

use http::StatusCode;
use lunarlight_moth::{App, Json, Query, Webhook};
use lunarlight_moth_auth::SameOrigin;
use lunarlight_moth_queue::AppQueues;
use lunarlight_problem::Problem;
use lunarlight_queue::Consumer;
use reef_checks::Said;
use reef_config::Severity;
use reef_engines::project::{
    self, Asked, Edit, Edited, Project, Refused, Survey, Uncommitted, Wanted,
};
use reef_model::{Key, Locale, Role, State};
use reef_store::Mode;
use reef_workflow::{Person, Standing};
use serde::{Deserialize, Serialize};

use crate::{Asker, Server, assist, hook, message, notes, problem, settle};

/// The application: every route of the API over `server`, and GitHub's
/// push at `/hooks/github` where `hook` checks its deliveries.
///
/// # Errors
///
/// None the API meets: a route Moth refuses, as [`App::route`] says, or a
/// queue consumed twice.
pub fn app(server: Server, hook: Option<Webhook>) -> Result<App<Server>, Box<dyn Error>> {
    let app = App::new(server)
        .get("/api/project", described)?
        .get("/api/queue", queue)?
        .get("/api/message", message::message)?
        .put("/api/message", save)?
        .post("/api/message/move", moved)?
        .post("/api/message/check", message::check)?
        .get("/api/message/context", assist::context)?
        .post("/api/message/suggest", assist::suggest)?
        .post("/api/translate", assist::again)?
        .get("/api/message/comments", notes::comments)?
        .post("/api/message/comments", notes::comment)?
        .get("/api/message/history", notes::history)?
        .post("/api/bulk", bulk)?
        .get("/api/conflicts", settle::conflicts)?
        .post("/api/conflicts/settle", settle::settle)?;
    let shared = Arc::clone(app.context());
    let random = Arc::clone(&shared.random);
    let queue = shared.retranslations.clone();
    let work = move |received| assist::retranslated(Arc::clone(&shared), received);
    let app = app.queue(Consumer::new(queue, work, random))?;
    match hook {
        Some(hook) => Ok(app.webhook("/hooks/github", hook, hook::github)?),
        None => Ok(app),
    }
}

/// The project as the editor shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Described {
    /// The source language.
    pub source: String,
    /// The way it is written: `ltr` or `rtl`.
    pub direction: &'static str,
    /// Each language it is translated into.
    pub locales: Vec<Language>,
}

/// A language the project is translated into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Language {
    /// Its tag, as `reef.toml` spells it.
    pub locale: String,
    /// The way it is written: `ltr` or `rtl`.
    pub direction: &'static str,
    /// The states of its workflow, in their order.
    pub states: Vec<String>,
    /// What whoever asks may do in it, whatever the message.
    pub may: May,
}

/// What somebody may do in a language, by the roles they hold there: what a
/// page offers them. Each route holds them to it again, and a message may
/// keep them from more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct May {
    /// Whether they may have a translation checked, and the engines asked: a
    /// translator's.
    pub translate: bool,
    /// Whether they may settle a conflict, and mark a translation outdated: a
    /// reviewer's.
    pub review: bool,
    /// Whether some move into the workflow's last state is theirs to make,
    /// which approving is.
    pub approve: bool,
}

/// The project's languages and their workflows.
async fn described(server: Arc<Server>, Asker(person): Asker) -> Json<Described> {
    let config = &server.config;
    let locales = config.project.locales.iter().map(|locale| Language {
        locale: locale.to_string(),
        direction: locale.direction().name(),
        states: config
            .workflow
            .get(locale)
            .states
            .iter()
            .map(ToString::to_string)
            .collect(),
        may: May {
            translate: server.holds(&person, locale, Role::TRANSLATOR),
            review: server.holds(&person, locale, Role::REVIEWER),
            approve: server.approves(&person, locale),
        },
    });
    Json(Described {
        source: config.project.source.to_string(),
        direction: config.project.source.direction().name(),
        locales: locales.collect(),
    })
}

/// The messages of a language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Queued {
    /// Each message, by catalog and key.
    pub messages: Vec<Listed>,
    /// The records that do not read, whose messages are left out.
    pub unkept: Vec<Noted>,
    /// The keys two branches moved apart, to settle first.
    pub conflicts: Vec<Noted>,
}

/// A message of the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listed {
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The first of its source's texts that says anything, which a person
    /// knows it by.
    pub source: String,
    /// The first of its translation's, where one does.
    pub translation: Option<String>,
    /// Where it stands: a state of the workflow, or `conflict`.
    pub state: String,
    /// What it is now, for an edit of it to name as what it saw.
    pub version: String,
}

/// What is said of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Noted {
    /// The file.
    pub path: String,
    /// What.
    pub what: String,
}

/// Where a key that two branches moved apart stands in the queue.
pub(crate) const CONFLICT: &str = "conflict";

/// The messages of `locale`, each where it stands, or only those in
/// `state`.
async fn queue(server: Arc<Server>, _: Asker, query: Query) -> Result<Json<Queued>, Problem> {
    let tag: String = query.parse("locale").map_err(|_| problem::unlisted(""))?;
    let state = query.get("state").ok().flatten().map(str::to_owned);
    let locale = language(&server, &tag)?;
    let survey = surveyed(&server, &locale).await?;
    let project = &survey.project;
    let mut messages = Vec::new();
    let mut unkept = notes(&project.unkept);
    // A catalog whose record does not read is left out; it is among `unkept`.
    let kept = project
        .targets
        .iter()
        .zip(&survey.standings)
        .filter_map(|(target, standings)| {
            Some((
                target,
                standings.as_ref()?,
                project.sources.get(target.source)?,
            ))
        });
    for (target, standings, source) in kept {
        for entry in source.catalog.entries.iter().filter(|entry| said(entry)) {
            let existing = target
                .catalog
                .entries
                .iter()
                .find(|has| has.key == entry.key);
            let standing = standings.get(&entry.key);
            let at = match standing {
                Some(standing) => standing.state.to_string(),
                None if existing.is_some() => CONFLICT.to_owned(),
                None => State::MISSING.to_owned(),
            };
            let missing = Standing::missing();
            let version = project::version(entry, existing, standing.unwrap_or(&missing));
            if state.as_ref().is_none_or(|state| *state == at) {
                messages.push(Listed {
                    path: target.path.clone(),
                    key: entry.key.to_string(),
                    source: first(entry).unwrap_or_default(),
                    translation: existing.and_then(first),
                    state: at,
                    version,
                });
            }
        }
    }
    unkept.retain(|note| note.path.contains(&format!("/{locale}/")));
    Ok(Json(Queued {
        messages,
        unkept,
        conflicts: notes(&project.conflicts),
    }))
}

/// A text, by its condition: empty for one that always applies, or a CLDR
/// plural category, or a format's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    /// When it is shown.
    pub when: String,
    /// The text.
    pub text: String,
}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    /// The check, by the name `reef.toml` sets it by.
    pub check: String,
    /// How serious it is: `error` blocks, `warn` does not.
    pub severity: String,
    /// The text it is in, by its condition.
    pub when: String,
    /// What is wrong.
    pub what: String,
}

/// A person's translation of a message.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Saved {
    /// The language.
    pub locale: String,
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The version they saw: the save is refused where the message moved
    /// since, and where they name none.
    #[serde(default)]
    pub seen: Option<String>,
    /// Its texts, each by its condition.
    pub texts: Vec<Text>,
    /// Where it moves; without one, where a new translation of theirs lands.
    #[serde(default)]
    pub to: Option<String>,
}

/// What came of an edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "lowercase")]
pub enum Outcome {
    /// It is written.
    Written {
        /// Where it stands now.
        state: String,
        /// What the checks warned of.
        warnings: Vec<Found>,
    },
    /// It failed the checks, and nothing is written.
    Failed {
        /// What failed, and what warned besides.
        problems: Vec<Found>,
    },
    /// It was not made.
    Refused {
        /// Why, in a word: `stale`, `unknown`, `unkept`, `moved`,
        /// `untranslated` or `unwritable`.
        why: String,
        /// What stands in its way.
        what: String,
        /// What to do.
        todo: String,
    },
}

/// A person's translation saved, held to the checks first.
async fn save(
    server: Arc<Server>,
    _: SameOrigin,
    Asker(person): Asker,
    Json(saved): Json<Saved>,
) -> Result<(StatusCode, Json<Outcome>), Problem> {
    let texts = saved
        .texts
        .iter()
        .map(|text| Said::new(&text.when, &text.text));
    let wanted = Wanted::Text {
        texts: texts.collect(),
        to: saved.to.map(State::new),
    };
    let placed = (saved.path, saved.key.as_str());
    let edit = asking(&server, &saved.locale, placed, saved.seen, wanted)?;
    one(&server, &person, edit).await
}

/// A translation to move.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Moving {
    /// The language.
    pub locale: String,
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The version they saw: the move is refused where the message moved
    /// since, and where they name none.
    #[serde(default)]
    pub seen: Option<String>,
    /// Where it moves.
    pub to: String,
}

/// A translation moved, as the workflow lets them.
async fn moved(
    server: Arc<Server>,
    _: SameOrigin,
    Asker(person): Asker,
    Json(moving): Json<Moving>,
) -> Result<(StatusCode, Json<Outcome>), Problem> {
    let wanted = Wanted::Move(State::new(moving.to));
    let placed = (moving.path, moving.key.as_str());
    let edit = asking(&server, &moving.locale, placed, moving.seen, wanted)?;
    one(&server, &person, edit).await
}

/// What to do with many messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Each moved to the last state of the language's workflow.
    Approve,
    /// Each marked outdated, a reviewer's to do.
    Outdated,
}

/// Many messages of one language, and what to do with them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Bulk {
    /// The language.
    pub locale: String,
    /// What to do.
    pub action: Action,
    /// Each message.
    pub messages: Vec<Named>,
}

/// A message, by its catalog and key, as it was seen.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Named {
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The version the queue listed it at. An approval names it, and is
    /// refused where the message changed since; marking it outdated may go
    /// without one, as that moves nothing forward.
    #[serde(default)]
    pub seen: Option<String>,
}

/// What came of each message of a bulk action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Done {
    /// What came of each, in their order.
    pub outcomes: Vec<Each>,
}

/// What came of one message of a bulk action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Each {
    /// The path of its catalog.
    pub path: String,
    /// Its key.
    pub key: String,
    /// What came of it.
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// Many messages approved or marked outdated, each held to the workflow
/// on its own, and each approval to the version it names.
async fn bulk(
    server: Arc<Server>,
    _: SameOrigin,
    Asker(person): Asker,
    Json(bulk): Json<Bulk>,
) -> Result<Json<Done>, Problem> {
    let locale = language(&server, &bulk.locale)?;
    let wanted = match bulk.action {
        Action::Approve => {
            let states = &server.config.workflow.get(&locale).states;
            let last = states.last().cloned();
            Wanted::Move(last.unwrap_or(State::new(State::MISSING)))
        }
        Action::Outdated => Wanted::Outdated,
    };
    // An approval of a message not seen at a version approves nothing.
    let approving = bulk.action == Action::Approve;
    let (unseen, seen): (Vec<_>, Vec<_>) = bulk
        .messages
        .into_iter()
        .enumerate()
        .partition(|(_, named)| approving && named.seen.is_none());
    let edits = seen.iter().map(|(_, named)| Edit {
        locale: locale.clone(),
        path: named.path.clone(),
        key: Key::new(named.key.as_str()),
        seen: named.seen.clone(),
        wanted: wanted.clone(),
    });
    let edited = edited(&server, &person, edits.collect()).await?;
    let stale = unseen
        .into_iter()
        .map(|named| (named, Edited::Refused(Refused::Stale)));
    let mut each: Vec<_> = seen.into_iter().zip(edited).chain(stale).collect();
    each.sort_by_key(|((at, _), _)| *at);
    let outcomes = each.into_iter().map(|((_, named), edited)| Each {
        path: named.path,
        key: named.key,
        outcome: outcome(&edited).1,
    });
    Ok(Json(Done {
        outcomes: outcomes.collect(),
    }))
}

/// The language of the project `tag` names, as `reef.toml` spells it.
pub(crate) fn language(server: &Server, tag: &str) -> Result<Locale, Problem> {
    let asked: Locale = tag.parse().map_err(|_| problem::unlisted(tag))?;
    let canonical = asked.canonical();
    let locales = server.config.project.locales.iter();
    let mut found = locales.filter(|locale| locale.canonical() == canonical);
    found.next().cloned().ok_or_else(|| problem::unlisted(tag))
}

/// The edit of the message `key` of the catalog at `path` in the language
/// `tag` names, as `reef.toml` spells it: whatever the request's spelling,
/// an edit, and what is kept of it, is of the project's language.
fn asking(
    server: &Server,
    tag: &str,
    (path, key): (String, &str),
    seen: Option<String>,
    wanted: Wanted,
) -> Result<Edit, Problem> {
    let locale = language(server, tag)?;
    Ok(Edit {
        locale,
        path,
        key: Key::new(key),
        seen,
        wanted,
    })
}

/// That the project's truth is its files, which the API reads and writes:
/// in `store` truth an edit writes a sheet and its record, two records, and
/// the API serves none of that yet, nor `hybrid` truth, where an edit is
/// made as in `store` truth and a sync brings it to the files.
pub(crate) fn truthful(server: &Server) -> Result<(), Problem> {
    match Mode::of(server.config.truth) {
        Mode::Files => Ok(()),
        Mode::Store => Err(problem::untruthful(
            "`store` truth is not served by the API yet: an edit there writes a sheet and its record, two records of the store",
        )),
        Mode::Hybrid => Err(problem::untruthful(
            "`hybrid` truth is not served by the API yet: an edit there is one of the store, which `reef sync` brings to the files",
        )),
    }
}

/// The project read for `locale`, with where each translation stands.
pub(crate) async fn surveyed(server: &Server, locale: &Locale) -> Result<Survey, Problem> {
    truthful(server)?;
    let paths = (server.listing)();
    let project = Project {
        config: &server.config,
        files: &server.files,
        paths: &paths,
        code: None,
    };
    let asked = Asked {
        locales: vec![locale.clone()],
        ..Asked::default()
    };
    let survey = project::survey(&project, &asked, &server.clock).await;
    survey.map_err(|why| problem::unread(&why))
}

/// What came of `edits` by `person`, their files written, all or none.
///
/// The edits are read, made and written under the server's lock, one call
/// at a time. A file that changed in between, as an editor or git changes
/// one, writes nothing and refuses each edit that was to be written as
/// stale.
async fn edited(
    server: &Server,
    person: &Person,
    edits: Vec<Edit>,
) -> Result<Vec<Edited>, Problem> {
    truthful(server)?;
    let paths = (server.listing)();
    let project = Project {
        config: &server.config,
        files: &server.files,
        paths: &paths,
        code: None,
    };
    let _writing = server.writing.0.lock().await;
    let made = project::edit(&project, person, &edits, &server.clock).await;
    let made = made.map_err(|why| problem::unread(&why))?;
    match project::commit(&server.files, &made.files).await {
        Ok(()) => {
            notes::edits(server, person, &edits, &made.edits).await;
            Ok(made.edits)
        }
        Err(Uncommitted::Changed(_)) => {
            let stale = |edited: Edited| match edited {
                Edited::Written { .. } => Edited::Refused(Refused::Stale),
                other => other,
            };
            Ok(made.edits.into_iter().map(stale).collect())
        }
        Err(Uncommitted::Unwritten { path, .. }) => Err(problem::unwritten(&path)),
    }
}

/// What came of the one edit `edit` by `person`, which names the version it
/// saw, with the status it is answered with.
async fn one(
    server: &Server,
    person: &Person,
    edit: Edit,
) -> Result<(StatusCode, Json<Outcome>), Problem> {
    // An edit of a message not seen at a version could write over what
    // nobody looked at.
    let edited = if edit.seen.is_some() {
        edited(server, person, vec![edit]).await?
    } else {
        Vec::new()
    };
    let stale = Edited::Refused(Refused::Stale);
    let edited = edited.into_iter().next().unwrap_or(stale);
    let (status, outcome) = outcome(&edited);
    Ok((status, Json(outcome)))
}

/// `edited` as the API answers it, with its status.
fn outcome(edited: &Edited) -> (StatusCode, Outcome) {
    match edited {
        Edited::Written {
            state, warnings, ..
        } => (
            StatusCode::OK,
            Outcome::Written {
                state: state.to_string(),
                warnings: found(warnings),
            },
        ),
        Edited::Failed(problems) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Outcome::Failed {
                problems: found(problems),
            },
        ),
        Edited::Refused(refused) => {
            let (why, status) = match refused {
                Refused::Stale => ("stale", StatusCode::CONFLICT),
                Refused::Unknown(_) => ("unknown", StatusCode::NOT_FOUND),
                Refused::Unkept(_) => ("unkept", StatusCode::CONFLICT),
                Refused::Moved(_) => ("moved", StatusCode::FORBIDDEN),
                Refused::Untranslated => ("untranslated", StatusCode::CONFLICT),
                Refused::Unwritable(_) => ("unwritable", StatusCode::UNPROCESSABLE_ENTITY),
            };
            let said = refused.to_string();
            let (what, todo) = said.split_once("; ").unwrap_or((said.as_str(), ""));
            let outcome = Outcome::Refused {
                why: why.to_owned(),
                what: what.to_owned(),
                todo: todo.to_owned(),
            };
            (status, outcome)
        }
    }
}

/// Whether `entry` says anything to translate.
pub(crate) fn said(entry: &reef_model::Entry) -> bool {
    entry
        .message
        .variants
        .iter()
        .any(|variant| !variant.text.is_empty())
}

/// The first text of `entry` that says anything.
fn first(entry: &reef_model::Entry) -> Option<String> {
    let mut texts = entry.message.variants.iter().map(|variant| &variant.text);
    texts.find(|text| !text.is_empty()).cloned()
}

/// `said` as the API writes it.
pub(crate) fn texts(said: &[Said]) -> Vec<Text> {
    let said = said.iter();
    said.map(|said| Text {
        when: said.when.clone(),
        text: said.text.clone(),
    })
    .collect()
}

/// `problems` as the API writes them.
pub(crate) fn found(problems: &[reef_checks::Problem]) -> Vec<Found> {
    let problems = problems.iter();
    problems
        .map(|problem| Found {
            check: problem.check.name().to_owned(),
            severity: severity(problem.severity),
            when: problem.when.clone(),
            what: problem.what.clone(),
        })
        .collect()
}

/// `severity` as `reef.toml` writes it.
fn severity(severity: Severity) -> String {
    format!("{severity:?}").to_lowercase()
}

/// `notes` as the API writes them.
fn notes(notes: &[reef_checks::Note]) -> Vec<Noted> {
    let notes = notes.iter();
    notes
        .map(|note| Noted {
            path: note.path.clone(),
            what: note.what.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests;
