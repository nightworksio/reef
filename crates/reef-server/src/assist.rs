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
use lunarlight_clock::Clock as _;
use lunarlight_json::{New, Node, Step};
use lunarlight_moth::{Json, Query};
use lunarlight_moth_auth::SameOrigin;
use lunarlight_pace::Failure;
use lunarlight_problem::Problem;
use lunarlight_queue::{Message, MessageId, Received, Unfit};
use reef_config::{Config, Per, Proposer};
use reef_context::{Place, Remembered, Term};
use reef_engines::project::{Asked, Picture, Pictures, Plan};
use reef_engines::{Done, Human, Job, Outcome, Run};
use reef_model::{ContextLevel, Fingerprint, Key, Locale, Role, Syntax};
use reef_workflow::{By, Flow, Person, Standing};
use serde::{Deserialize, Serialize};

use crate::api::{Found, Text, found, language, texts};
use crate::truth::{self, Reading, Unwritten};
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
    /// Its picture in the running app, where `reef screenshots` took one:
    /// [`picture`](crate::picture) answers it by its digest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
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
        locales: vec![locale.clone()],
        engine: Some("human".to_owned()),
        level: Some(ContextLevel::Code),
        messages: BTreeSet::from([(path.clone(), Key::new(&key))]),
        ..Asked::default()
    };
    let config = narrowed(&server, &wanted)?;
    let reading = Reading::read(&server, &config, &locale).await?;
    let plan = reading.plan(&wanted).await?;
    let job = job(&plan, &path, &key)?;
    let shown = job.shown().unwrap_or(job.message());
    // A picture helps and is asked for by nobody: without one that reads, the
    // rest is there.
    let pictures = Pictures::read(&server.files, false).await;
    let pictures = pictures.unwrap_or_default();
    Ok(Json(Context {
        glossary: shown.glossary.clone(),
        memory: shown.memory.clone(),
        usages: shown.usages.clone(),
        picture: pictures.of(&Key::new(&key)).cloned(),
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
    spending(&server, &person, &locale).await?;
    let wanted = Asked {
        locales: vec![locale.clone()],
        engine: asked.engine,
        messages: BTreeSet::from([(asked.path.clone(), Key::new(&asked.key))]),
        ..Asked::default()
    };
    let config = narrowed(&server, &wanted)?;
    let reading = Reading::read(&server, &config, &locale).await?;
    let plan = reading.plan(&wanted).await?;
    let job = job(&plan, &asked.path, &asked.key)?;
    let human = Human::default();
    let run = Run::new(&server.engines, &human, &server.cache, &config).counting(&server.spent);
    let done = run.translate(std::slice::from_ref(job)).await;
    let per = config.budget.map(|budget| budget.per).unwrap_or_default();
    suggestion(done.into_iter().next(), per).map(Json)
}

/// That `person` may have the engines asked for `locale`: they hold a role
/// there that includes a translator's, and the server's budget is not
/// spent. Every route that spends on the engines asks it first.
async fn spending(server: &Server, person: &Person, locale: &Locale) -> Result<(), Problem> {
    if !server.holds(person, locale, Role::TRANSLATOR) {
        return Err(problem::unpermitted(locale));
    }
    let Some(budget) = server.config.budget else {
        return Ok(());
    };
    let reached = server.spent.reached(budget.tokens).await;
    if reached.map_err(|_| problem::unstored())? {
        return Err(problem::spent(budget.per));
    }
    Ok(())
}

/// What came of a message as a suggestion: none where the budget ran out
/// before an engine was asked. A route that asks a person after an engine
/// that proposed nothing still says why it did not.
fn suggestion(done: Option<Done>, per: Per) -> Result<Suggestion, Problem> {
    let Some(Done { outcome, errors }) = done else {
        return Ok(Suggestion::Unasked);
    };
    let silent = errors.iter().map(|(engine, error)| Silent {
        engine: engine.clone(),
        why: error.plainly(),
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
        Outcome::Stopped => return Err(problem::spent(per)),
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

impl Retranslate {
    /// The type of the event a queue carries one as.
    pub const EVENT: &str = "com.github.nightworksio.reef.retranslate";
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

/// The states of `locale`'s workflow in which an engine's translation may take
/// the place of the one there: none where no engine this server has is asked
/// for the language.
pub(crate) fn replaced(server: &Server, locale: &Locale) -> Vec<String> {
    let mut route = server.config.route.get(locale).iter();
    let asks = route.any(|proposer| match proposer {
        Proposer::Engine(id) => server.engines.contains_key(id),
        Proposer::Memory | Proposer::Human => false,
    });
    let flow = Flow::of(&server.config, locale);
    // The workflow looks at the state it leaves, and at no text.
    let print = Fingerprint::of_message(&reef_model::Message::new(Syntax::Plain, ""));
    let states = flow.workflow().states.iter().filter(|state| {
        let standing = Standing {
            state: (*state).clone(),
            ..Standing::missing()
        };
        let now = server.clock.now();
        asks && flow.propose(&standing, "", (&print, &print), now).is_ok()
    });
    states.map(ToString::to_string).collect()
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
    spending(&server, &person, &locale).await?;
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
/// What stops it, each tried again: the project could not be read, a message
/// changed while the engines were asked, or it could not be written.
pub(crate) async fn retranslated(
    server: Arc<Server>,
    received: Received<Retranslate>,
) -> Result<(), Failure> {
    let job = received.into_message();
    let locale = language(&server, &job.locale).map_err(|_| Failure::never("no such language"))?;
    let messages = job.messages.into_iter();
    let wanted = Asked {
        locales: vec![locale.clone()],
        engine: job.engine,
        messages: messages.map(|(path, key)| (path, Key::new(&key))).collect(),
        ..Asked::default()
    };
    let written = remade(&server, &locale, wanted).await.map_err(|problem| {
        let detail = problem.detail().unwrap_or_default().to_owned();
        Failure::again(detail)
    })?;
    written.map_err(|unwritten| Failure::again(why(&unwritten)))
}

/// What is `wanted` in `locale` translated by the engines, and whether what
/// passed was written.
async fn remade(
    server: &Server,
    locale: &Locale,
    mut wanted: Asked,
) -> Result<Result<(), Unwritten>, Problem> {
    let config = narrowed(server, &wanted)?;
    let reading = Reading::read(server, &config, locale).await?;
    // One in conflict is left as it is until somebody chooses, and a run that
    // names no message is one of every message.
    let messages = &mut wanted.messages;
    messages.retain(|(path, key)| !reading.apart(path, key));
    if messages.is_empty() {
        return Ok(Ok(()));
    }
    let plan = reading.plan(&wanted).await?;
    let human = Human::default();
    let run = Run::new(&server.engines, &human, &server.cache, &config).counting(&server.spent);
    let done = run.translate(plan.jobs()).await;
    let translated = plan.finish(&config, done, &server.clock);
    let _writing = server.writing.turn().await;
    let written = reading.write(translated.files, &By::Reef).await;
    if written.is_ok() {
        crate::notes::translated(server, &translated.messages).await;
    }
    Ok(written)
}

/// Why what a job made was not written.
fn why(unwritten: &Unwritten) -> String {
    match unwritten {
        Unwritten::Changed(path) => format!("`{path}` changed while the engines were asked"),
        Unwritten::File(path) => format!("`{path}` could not be written"),
        Unwritten::Store => "the store did not take what the engines answered".to_owned(),
    }
}

/// The project's settings as `asked` narrows them.
fn narrowed(server: &Server, asked: &Asked) -> Result<Config, Problem> {
    let config = asked.narrow(&server.config).map_err(problem::unrouted)?;
    Ok(truth::settings(server, config))
}

/// The one job of `plan`, which asked for the message `key` of the catalog
/// at `path` alone, where the project has it.
fn job<'p>(plan: &'p Plan, path: &str, key: &str) -> Result<&'p Job, Problem> {
    let job = plan.jobs().first();
    job.ok_or_else(|| problem::unknown(path, key))
}

#[cfg(test)]
mod tests;
