//! The project the tools work on, and the call of each.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use lunarlight_clock::Clock;
use lunarlight_files::DynFiles;
use lunarlight_lock::Lock;
use lunarlight_mcp::{Ask, Error, Outcome, Server};
use lunarlight_redact::Redactor;
use reef_config::{Config, McpTool};
use reef_engines::project::{Asked, Project, Survey, Uncommitted, Unread, Written, commit};
use reef_engines::{DynEngine, Spent, project};
use reef_model::{Key, Locale};
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::answer::{Answer, Answered, short};
use crate::offer;

/// The paths of every file of the project, from its root, as its host lists
/// them now.
pub type Listing = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// The files of a project, as a host hands them over.
pub(crate) type Port = Arc<dyn DynFiles + Send>;

/// The engines of a project, as a host built them.
pub struct Engines {
    /// Each by its id, reached through the egress it was built with.
    pub(crate) built: BTreeMap<String, Box<dyn DynEngine + Send>>,
    /// What everything they are sent passes first.
    pub(crate) redactor: Redactor,
    /// The tokens they were asked for by every call: `[context.budget]`
    /// holds them together.
    pub(crate) spent: Arc<Spent>,
    /// Held while they are asked, so that two calls never pay for one
    /// message twice.
    pub(crate) asking: Lock<()>,
}

impl Engines {
    /// The engines `built`, by their ids, everything they are sent through
    /// `redactor`.
    #[must_use]
    pub fn new(built: BTreeMap<String, Box<dyn DynEngine + Send>>, redactor: Redactor) -> Self {
        Self {
            built,
            redactor,
            spent: Arc::default(),
            asking: Lock::new(()),
        }
    }

    /// The same, what they spend counted in `spent`, with what else the
    /// process has them do.
    #[must_use]
    pub fn counting(mut self, spent: Arc<Spent>) -> Self {
        self.spent = spent;
        self
    }
}

/// A project, as `reef mcp` serves it to a coding assistant.
pub struct Reef {
    pub(crate) config: Config,
    pub(crate) files: Port,
    listing: Listing,
    pub(crate) clock: Arc<dyn Clock + Send>,
    /// What every answer passes: the keys and tokens the process holds.
    pub(crate) withheld: Redactor,
    pub(crate) engines: Engines,
    /// Held from the reading of what is changed to its writing, so that two
    /// changes at once are made one after the other.
    pub(crate) writing: Arc<Lock<()>>,
}

/// It names no file, no key and no engine.
impl fmt::Debug for Reef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reef")
            .field("mcp", &self.config.mcp)
            .finish_non_exhaustive()
    }
}

impl Reef {
    /// The project `config` describes, whose files are `files`, those
    /// `listing` names, at the time `clock` tells; every answer through
    /// `withheld`, which knows the secrets of the process, and its
    /// translations by `engines`.
    #[must_use]
    pub fn new(
        config: Config,
        (files, listing): (Port, Listing),
        clock: Arc<dyn Clock + Send>,
        withheld: Redactor,
        engines: Engines,
    ) -> Self {
        Self {
            config,
            files,
            listing,
            clock,
            withheld,
            engines,
            writing: Arc::new(Lock::new(())),
        }
    }

    /// The same, each change made while it holds `writing`, which whatever
    /// else of the process writes these files holds too.
    #[must_use]
    pub fn writing(mut self, writing: Arc<Lock<()>>) -> Self {
        self.writing = writing;
        self
    }

    /// The server of the protocol that lists the tools the project opens.
    ///
    /// # Errors
    ///
    /// None a project meets: a tool `lunarlight-mcp` refuses to list.
    pub fn server(&self) -> Result<Server, Error> {
        offer::server(&self.config.mcp)
    }

    /// What `ask` is answered with. A tool the project does not open is not
    /// one, and neither is anything but a tool.
    pub async fn answer(&self, ask: &Ask) -> Outcome {
        let Ask::Tool { name, arguments } = ask else {
            return Outcome::Failed;
        };
        let open = McpTool::named(name).filter(|tool| self.config.mcp.opens(*tool));
        let Some(tool) = open else {
            return Outcome::Failed;
        };
        let answered = match self.called(tool, arguments).await {
            Ok(answer) | Err(answer) => answer,
        };
        answered.outcome(&self.withheld)
    }

    async fn called(&self, tool: McpTool, arguments: &str) -> Answered {
        match tool {
            McpTool::Search => self.search(read(arguments)?).await,
            McpTool::Show => self.show(read(arguments)?).await,
            McpTool::Check => self.check(read(arguments)?).await,
            McpTool::Add => self.add(read(arguments)?).await,
            McpTool::Translate => self.translate(read(arguments)?).await,
        }
    }

    /// The paths of the project's files now.
    pub(crate) fn paths(&self) -> Vec<String> {
        (self.listing)()
    }

    /// The project over the files at `paths`.
    pub(crate) fn project<'p>(&'p self, paths: &'p [String]) -> Project<'p, Port> {
        Project {
            config: &self.config,
            files: &self.files,
            paths,
            code: None,
        }
    }

    /// The project's texts, with its translations into `locales`, or in the
    /// source language alone where that is none.
    pub(crate) async fn read(
        &self,
        paths: &[String],
        locales: Option<Vec<Locale>>,
    ) -> Result<Survey, Answer> {
        let project = self.project(paths);
        let read = match locales {
            Some(locales) => {
                let asked = Asked {
                    locales,
                    ..Asked::default()
                };
                project::survey(&project, &asked, &self.clock).await
            }
            None => project::sources(&project, &self.clock).await,
        };
        read.map_err(|why| unread(&why))
    }

    /// The languages `tags` name, as `reef.toml` spells them: none for none,
    /// which is every language.
    pub(crate) fn languages(&self, tags: &[String]) -> Result<Vec<Locale>, Answer> {
        let locales = &self.config.project.locales;
        let known = |tag: &String| {
            let asked = tag.parse::<Locale>().ok()?.canonical();
            locales.iter().find(|locale| locale.canonical() == asked)
        };
        let found: Option<Vec<Locale>> = tags.iter().map(|tag| known(tag).cloned()).collect();
        found.ok_or_else(|| {
            let every: Vec<String> = locales.iter().map(ToString::to_string).collect();
            Answer::refused(
                "no_such_language",
                "The project is not translated into a language that was named. Name one of \
                 `languages`.",
                json!({ "languages": every, "source": self.config.project.source.to_string() }),
            )
        })
    }

    /// Writes `written`, all of it or none. Whoever calls it holds
    /// [`writing`](Self::writing).
    pub(crate) async fn write(&self, written: &[Written]) -> Result<(), Answer> {
        match commit(&self.files, written).await {
            Ok(()) => Ok(()),
            Err(Uncommitted::Changed(path)) => Err(Answer::refused(
                "changed",
                "A file changed since it was read, so nothing was written. Call the tool again.",
                json!({ "path": path }),
            )),
            Err(Uncommitted::Unwritten { path, .. }) => Err(Answer::refused(
                "unwritten",
                "A file could not be written, so nothing was. Tell the person whose project it \
                 is: its directory may be read-only.",
                json!({ "path": path }),
            )),
        }
    }
}

/// The arguments of a tool, which its schema held already.
fn read<T: DeserializeOwned>(arguments: &str) -> Result<T, Answer> {
    serde_json::from_str(arguments).map_err(|_| {
        Answer::refused(
            "arguments",
            "The arguments are not those of the tool. Read its input schema.",
            json!({}),
        )
    })
}

/// That the project cannot be read, and which file stops it.
pub(crate) fn unread(why: &Unread) -> Answer {
    Answer::refused(
        "unread",
        "A file the project cannot do without does not read. Put it right first.",
        json!({ "path": why.path, "what": short(&why.what) }),
    )
}

/// Those of `keys` that no catalog of `survey` has in the source language.
pub(crate) fn unknown<'k>(survey: &Survey, keys: &'k BTreeSet<Key>) -> Vec<&'k str> {
    let sources = survey.project.sources.iter();
    let known: BTreeSet<&Key> = sources
        .flat_map(|source| source.catalog.entries.iter().map(|entry| &entry.key))
        .collect();
    let missing = keys.iter().filter(|key| !known.contains(key));
    missing.map(Key::as_str).collect()
}

/// `keys` as the project's keys, each once.
pub(crate) fn keys(keys: Vec<String>) -> BTreeSet<Key> {
    keys.into_iter().map(Key::new).collect()
}

#[cfg(test)]
mod tests;
