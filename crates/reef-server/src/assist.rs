//! What helps a person translate a message, beside the message itself.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `GET /api/message/context?locale=&path=&key=` | the glossary's terms in a message, the memory's matches and where the code uses it |
//! | `POST /api/message/suggest` | an engine's translation of a message, held to the checks and written nowhere |
//! | `POST /api/translate` | messages translated again by the engines, by a job the request queues |
//!
//! What an engine is sent passes the server's redactor first, and leaves
//! through the egress its host built the engine with, as in `reef
//! translate`. A suggestion is the editor's to show: nothing of it is
//! written until a person saves it, held to the checks again then. A job
//! writes as `reef translate` writes: each translation held to the checks,
//! landing only where the workflow lets an engine's, its files all or none.

use std::collections::BTreeSet;
use std::sync::Arc;

use http::StatusCode;
use lunarlight_json::{New, Node, Step};
use lunarlight_moth::{Failure, Json, Query};
use lunarlight_moth_auth::SameOrigin;
use lunarlight_moth_queue::{Message, MessageId, Received, Unfit};
use lunarlight_problem::Problem;
use reef_config::Config;
use reef_context::{Code, Place, Remembered, Term};
use reef_engines::project::{self, Asked, Plan, Project, Uncommitted};
use reef_engines::{Done, EngineError, Human, Job, Outcome, Run};
use reef_model::{ContextLevel, Key, Locale, Role};
use reef_workflow::Person;
use serde::{Deserialize, Serialize};

use crate::api::{Found, Text, found, language, texts};
use crate::{Asker, Server, problem};

/// What a person is shown beside a message, as an engine of the language's
/// level would be told it, at the level of the code: each text through the
/// redactor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Context {
    /// The glossary's terms in it.
    pub glossary: Vec<Term>,
    /// Earlier translations of texts like it, best first.
    pub memory: Vec<Remembered>,
    /// Where the code uses it, where the host scanned the code.
    pub usages: Vec<Place>,
}

/// What the editor shows beside the message `key` of the catalog at `path`
/// in `locale`.
pub(crate) async fn context(
    server: Arc<Server>,
    _: Asker,
    query: Query,
) -> Result<Json<Context>, Problem> {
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
    let wanted = Asked {
        locales: vec![locale],
        engine: Some("human".to_owned()),
        level: Some(ContextLevel::Code),
        messages: BTreeSet::from([(path.clone(), Key::new(&key))]),
        ..Asked::default()
    };
    let (_, plan) = planned(&server, &wanted).await?;
    let job = job(&plan, &path, &key)?;
    let shown = job.shown().unwrap_or(job.message());
    Ok(Json(Context {
        glossary: shown.glossary.clone(),
        memory: shown.memory.clone(),
        usages: shown.usages.clone(),
    }))
}

/// A suggestion asked for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Suggest {
    /// The language.
    pub locale: String,
    /// The path of its catalog in the language.
    pub path: String,
    /// Its key.
    pub key: String,
    /// The one engine to ask, by its id; without one, the language's route.
    #[serde(default)]
    pub engine: Option<String>,
}

/// What came of a suggestion: nothing of it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "lowercase")]
pub enum Suggestion {
    /// An engine's translation, which passed the checks.
    Proposed {
        /// Who proposed it: an engine's id, or `tm-exact`.
        engine: String,
        /// Its texts, each by its condition.
        texts: Vec<Text>,
        /// What the checks warned of.
        warnings: Vec<Found>,
    },
    /// No proposal passed the checks: the last, where there was one, to
    /// start from, and what the checks found in it.
    Failed {
        /// The last proposal's texts.
        texts: Option<Vec<Text>>,
        /// What failed, and what warned besides.
        problems: Vec<Found>,
        /// Each time an engine that was to be asked proposed nothing, and why.
        silent: Vec<Silent>,
    },
    /// No engine was asked: the route asks a person alone.
    Unasked,
}

/// An engine that proposed nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Silent {
    /// The engine, by its id.
    pub engine: String,
    /// Why, as somebody who translates is told it.
    pub why: &'static str,
}

/// Why an engine proposed nothing, as somebody who translates is told it:
/// what its service said is for whoever runs it, and is left out.
fn silence(error: &EngineError) -> &'static str {
    match error {
        EngineError::Unanswered(_) => "it did not answer",
        EngineError::Status { .. } => "its service refused the request",
        EngineError::Malformed(_) => "it answered with something that is no translation",
        EngineError::Refused(_) => "it declined to translate this",
        EngineError::Truncated => "its answer was cut off",
        EngineError::OverBudget { .. } => "the message is more than it may be sent at once",
        EngineError::Withheld => "the message holds something that is sent to no engine",
        EngineError::Unsendable(_) => "the message cannot be written the way it reads one",
        EngineError::Unready(_) => "it is not set up",
        EngineError::Queued => "a person is asked in its place",
    }
}

/// An engine's translation of a message, held to the checks, which the
/// editor shows for the person to save or not. Only someone who may have
/// the engines asked for the language asks, within the server's budget.
pub(crate) async fn suggest(
    server: Arc<Server>,
    Asker(person): Asker,
    _: SameOrigin,
    Json(asked): Json<Suggest>,
) -> Result<Json<Suggestion>, Problem> {
    let locale = language(&server, &asked.locale)?;
    spending(&server, &person, &locale)?;
    let wanted = Asked {
        locales: vec![locale],
        engine: asked.engine,
        messages: BTreeSet::from([(asked.path.clone(), Key::new(&asked.key))]),
        ..Asked::default()
    };
    let (config, plan) = planned(&server, &wanted).await?;
    let job = job(&plan, &asked.path, &asked.key)?;
    let human = Human::default();
    let run = Run::new(&server.engines, &human, &server.cache, &config).counting(&server.spent);
    let done = run.translate(std::slice::from_ref(job)).await;
    suggestion(done.into_iter().next()).map(Json)
}

/// That `person` may have the engines asked for `locale`: they hold a role
/// there that includes a translator's, and the server's budget is not
/// spent. Every route that spends on the engines asks it first.
fn spending(server: &Server, person: &Person, locale: &Locale) -> Result<(), Problem> {
    if !server.holds(person, locale, Role::TRANSLATOR) {
        return Err(problem::unpermitted(locale));
    }
    let budget = server.config.budget.map(|budget| budget.per_run);
    if budget.is_some_and(|most| server.spent.tokens() >= most) {
        return Err(problem::spent());
    }
    Ok(())
}

/// What came of a message as a suggestion: none where the budget ran out
/// before an engine was asked. A route that asks a person after an engine
/// that proposed nothing still says why it did not.
fn suggestion(done: Option<Done>) -> Result<Suggestion, Problem> {
    let Some(Done { outcome, errors }) = done else {
        return Ok(Suggestion::Unasked);
    };
    let silent = errors.iter().map(|(engine, error)| Silent {
        engine: engine.clone(),
        why: silence(error),
    });
    let silent: Vec<Silent> = silent.collect();
    Ok(match outcome {
        Outcome::Translated(translation) => Suggestion::Proposed {
            engine: translation.engine().to_owned(),
            texts: texts(translation.texts()),
            warnings: found(translation.warnings()),
        },
        Outcome::Failed { problems, proposal } => Suggestion::Failed {
            texts: proposal.map(|proposal| texts(&proposal.texts)),
            problems: found(&problems),
            silent,
        },
        Outcome::Queued(Some(attempt)) => Suggestion::Failed {
            texts: Some(texts(&attempt.proposal().texts)),
            problems: found(attempt.problems()),
            silent,
        },
        Outcome::Queued(None) if silent.is_empty() => Suggestion::Unasked,
        Outcome::Queued(None) => Suggestion::Failed {
            texts: None,
            problems: Vec::new(),
            silent,
        },
        Outcome::Stopped => return Err(problem::spent()),
    })
}

/// Messages to translate again.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Again {
    /// Their language.
    pub locale: String,
    /// Each by the path of its catalog in the language and its key.
    pub messages: Vec<Placed>,
    /// The one engine to ask, by its id; without one, the language's route.
    #[serde(default)]
    pub engine: Option<String>,
}

/// A message, by the path of its catalog in the language and its key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Placed {
    /// The path of its catalog.
    pub path: String,
    /// Its key.
    pub key: String,
}

/// The job a translation again is, as its queue keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retranslate {
    /// The language, as `reef.toml` spells it.
    pub locale: String,
    /// Each message, as the path of its catalog and its key.
    pub messages: Vec<(String, String)>,
    /// The one engine to ask, where one was named.
    pub engine: Option<String>,
}

impl Message for Retranslate {
    fn json<R>(&self, write: impl FnOnce(&New<'_>) -> R) -> R {
        let messages = self.messages.iter().map(|(path, key)| {
            New::Object(vec![("path", New::String(path)), ("key", New::String(key))])
        });
        let engine = self.engine.as_deref().map_or(New::Null, New::String);
        write(&New::Object(vec![
            ("locale", New::String(&self.locale)),
            ("messages", New::Array(messages.collect())),
            ("engine", engine),
        ]))
    }

    fn read(node: Node<'_>) -> Result<Self, Unfit> {
        let text = |node: Node<'_>, key: &str| {
            let value = node.get(Step::Key(key)).and_then(|value| value.as_str());
            value
                .map(str::to_owned)
                .ok_or(Unfit::new(format!("it has no {key}")))
        };
        let messages = node.get(Step::Key("messages"));
        let messages = messages.ok_or(Unfit::new("it has no messages"))?.children();
        let messages = messages.map(|message| Ok((text(message, "path")?, text(message, "key")?)));
        let engine = node
            .get(Step::Key("engine"))
            .and_then(|engine| engine.as_str());
        Ok(Self {
            locale: text(node, "locale")?,
            messages: messages.collect::<Result<_, Unfit>>()?,
            engine: engine.map(str::to_owned),
        })
    }
}

/// That a job was queued, under its id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Queued {
    /// The job's id.
    pub job: String,
}

/// Messages translated again by the engines: a job queued for it, so that
/// no request waits for an engine. Only someone who may have the engines
/// asked for the language asks, while the server's budget is not spent.
pub(crate) async fn again(
    server: Arc<Server>,
    Asker(person): Asker,
    _: SameOrigin,
    Json(asked): Json<Again>,
) -> Result<(StatusCode, Json<Queued>), Problem> {
    let locale = language(&server, &asked.locale)?;
    spending(&server, &person, &locale)?;
    if asked.messages.is_empty() {
        return Err(problem::unnamed());
    }
    let wanted = Asked {
        engine: asked.engine.clone(),
        ..Asked::default()
    };
    wanted.narrow(&server.config).map_err(problem::unrouted)?;
    let job = Retranslate {
        locale: locale.to_string(),
        messages: (asked.messages.into_iter())
            .map(|placed| (placed.path, placed.key))
            .collect(),
        engine: asked.engine,
    };
    let id = MessageId::drawn(server.random.as_ref()).map_err(|_| problem::unjobbed())?;
    let sent = server
        .retranslations
        .send(server.sender.as_ref(), id.clone(), &job);
    sent.await.map_err(|_| problem::unjobbed())?;
    let queued = Queued {
        job: id.as_str().to_owned(),
    };
    Ok((StatusCode::ACCEPTED, Json(queued)))
}

/// The work of a job: its messages translated by the engines, and what
/// passed written all or none, under the lock edits are written under.
///
/// # Errors
///
/// What stops it, each tried again: the project could not be read, a file
/// changed while the engines were asked, or one could not be written.
pub(crate) async fn retranslated(
    server: Arc<Server>,
    received: Received<Retranslate>,
) -> Result<(), Failure> {
    let job = received.into_message();
    let locale = language(&server, &job.locale).map_err(|_| Failure::never("no such language"))?;
    let messages = job.messages.into_iter();
    let wanted = Asked {
        locales: vec![locale],
        engine: job.engine,
        messages: messages.map(|(path, key)| (path, Key::new(&key))).collect(),
        ..Asked::default()
    };
    let (config, plan) = planned(&server, &wanted).await.map_err(|problem| {
        let detail = problem.detail().unwrap_or_default().to_owned();
        Failure::again(detail)
    })?;
    let human = Human::default();
    let run = Run::new(&server.engines, &human, &server.cache, &config).counting(&server.spent);
    let done = run.translate(plan.jobs()).await;
    let translated = plan.finish(&config, done, &server.clock);
    let _writing = server.writing.0.lock().await;
    let committed = project::commit(&server.files, &translated.files).await;
    committed.map_err(|uncommitted| Failure::again(unwritten(&uncommitted)))?;
    crate::notes::translated(&server, &translated.messages).await;
    Ok(())
}

/// Why a job's files were not written.
fn unwritten(uncommitted: &Uncommitted) -> String {
    match uncommitted {
        Uncommitted::Changed(path) => format!("`{path}` changed while the engines were asked"),
        Uncommitted::Unwritten { path, .. } => format!("`{path}` could not be written"),
    }
}

/// The project planned as `asked` narrows it, with the settings it was
/// planned by.
async fn planned(server: &Server, asked: &Asked) -> Result<(Config, Plan), Problem> {
    let config = asked.narrow(&server.config).map_err(problem::unrouted)?;
    crate::api::truthful(server)?;
    let paths = (server.listing)();
    let code: Option<&(dyn Code + Sync)> = match &server.code {
        Some(code) => Some(code.as_ref()),
        None => None,
    };
    let project = Project {
        config: &config,
        files: &server.files,
        paths: &paths,
        code,
    };
    let plan = project::plan(&project, asked, &server.redactor, &server.clock).await;
    let plan = plan.map_err(|why| problem::unread(&why))?;
    Ok((config, plan))
}

/// The one job of `plan`, which asked for the message `key` of the catalog
/// at `path` alone, where the project has it.
fn job<'p>(plan: &'p Plan, path: &str, key: &str) -> Result<&'p Job, Problem> {
    let job = plan.jobs().first();
    job.ok_or_else(|| problem::unknown(path, key))
}

#[cfg(test)]
mod tests;
