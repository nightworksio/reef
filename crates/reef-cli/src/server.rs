//! What `reef edit`, `reef serve` and `reef invite` share: the project read,
//! and the server over it.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lunarlight_moth_auth::Csrf;
use lunarlight_moth_queue::{Queue, QueueName};
use lunarlight_moth_tokio::Host;
use lunarlight_shown::Shown;
use reef_config::Config;
use reef_engines::DynEngine;
use reef_server::{Server, Store, Writing};
use reef_store::{Mode, Notes};

use crate::translate::{self, Environment, mistakes};
use crate::walk;

/// The configuration, from the project's root, unless `--config` says.
const CONFIG: &str = "reef.toml";

/// The queue of the pushes' runs, which nothing sends to yet: no hook is
/// mounted until something consumes it.
const PUSHES: &str = "pushes";

/// The queue of the translations asked for again.
const RETRANSLATIONS: &str = "retranslations";

/// Why a command stopped.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stopped {
    /// It was not run as it says it is: `why`, and its usage.
    Usage(String, &'static str),
    /// What it was run on, or with, does not let it.
    Refused(String),
}

impl Stopped {
    pub(crate) const fn code(&self) -> u8 {
        match self {
            Self::Usage(..) => 2,
            Self::Refused(_) => 1,
        }
    }
}

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(why, usage) => write!(f, "{}\nusage: {usage}", Shown(why)),
            Self::Refused(why) => f.write_str(why),
        }
    }
}

/// That `why` stopped a command, which its usage does not help with.
pub(crate) fn refused(why: impl fmt::Display) -> Stopped {
    Stopped::Refused(why.to_string())
}

/// The options `arguments` give, in their order, each `--name value` or
/// `--name=value`, or a name of `switches` alone.
///
/// # Errors
///
/// An option that is none of `known` and `switches`, one without its value,
/// and a switch with one.
pub(crate) fn options<'a>(
    arguments: &[&'a str],
    known: &[&str],
    switches: &[&str],
) -> Result<Vec<(&'a str, &'a str)>, String> {
    let mut found = Vec::new();
    let mut rest = arguments.iter().copied();
    while let Some(argument) = rest.next() {
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (argument, None),
        };
        let value = if switches.contains(&name) {
            if inline.is_some() {
                return Err(format!("`{name}` takes no value"));
            }
            ""
        } else if known.contains(&name) {
            let value = inline.or_else(|| rest.next());
            value.ok_or_else(|| format!("`{name}` needs a value"))?
        } else {
            return Err(format!("`{name}` is not an option of it"));
        };
        found.push((name, value));
    }
    Ok(found)
}

/// The configuration of the project at `root`, which `file` names from it
/// where it is not `reef.toml`.
///
/// # Errors
///
/// One that cannot be read, or that has a mistake; and one whose truth is
/// not in the files, which the API does not serve yet.
pub(crate) fn configured(root: &Path, file: Option<&str>) -> Result<Config, Stopped> {
    let file = file.unwrap_or(CONFIG);
    let text = fs::read_to_string(root.join(file)).map_err(|error| {
        refused(format!(
            "{} cannot be read: {error}; `reef init` writes one",
            Shown(file)
        ))
    })?;
    let config = reef_config::read(file, &text).map_err(|errors| refused(mistakes(&errors)))?;
    match Mode::of(config.truth) {
        Ok(Mode::Files) => Ok(config),
        Ok(Mode::Store) => Err(refused(
            "`truth = \"store\"` is not served yet; set `truth = \"files\"` in `[project]`",
        )),
        Err(waits) => Err(refused(waits)),
    }
}

/// Runs `work` on a runtime of this thread's.
pub(crate) fn blocking<T>(work: impl Future<Output = Result<T, Stopped>>) -> Result<T, Stopped> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime
        .map_err(|error| refused(format!("no runtime: {error}")))?
        .block_on(work)
}

/// The server over the project at `root`, on what `host` hands out: a
/// change is taken from a page `csrf` knows, and what people said and did is
/// kept in `notes`, where there is a store.
///
/// It serves without the engines it could not set up, and answers why for
/// each.
///
/// # Errors
///
/// An engine given a key that is not its own, as `reef translate` refuses
/// one, and rules of redaction that do not build.
pub(crate) async fn over(
    root: &Path,
    config: Config,
    environment: &Environment,
    host: &Host,
    csrf: Csrf,
    notes: Option<Notes<Store>>,
) -> Result<(Server, Vec<String>), Stopped> {
    let tokens = translate::tokens(None, environment);
    let secrets = translate::engine_secrets(&config, environment, &tokens).map_err(refused)?;
    let redactor = translate::redactor(&config, &secrets, tokens);
    let redactor = redactor.await.map_err(refused)?;
    let client = lunarlight_egress_reqwest::client;
    let (built, unbuilt) = reef_engines::build(&config, &secrets, client).await;
    let boxed = |engine| Box::new(engine) as Box<dyn DynEngine + Send>;
    let engines: BTreeMap<_, _> = built
        .into_iter()
        .map(|(id, engine)| (id, boxed(engine)))
        .collect();
    let code = translate::scan(root, &config, &walk::files(root));
    let listed = PathBuf::from(root);
    let server = Server {
        files: Arc::new(host.files(root)),
        listing: Arc::new(move || walk::files(&listed)),
        clock: Arc::new(host.clock()),
        csrf,
        pushes: Queue::new(QueueName::new(PUSHES).map_err(refused)?),
        retranslations: Queue::new(QueueName::new(RETRANSLATIONS).map_err(refused)?),
        sender: host.queue(),
        random: Arc::new(host.random()),
        engines,
        redactor,
        spent: reef_engines::Spent::default(),
        cache: reef_engines::InMemory::default(),
        code: Some(Arc::new(code)),
        notes,
        writing: Writing::default(),
        config,
    };
    Ok((server, unbuilt.iter().map(ToString::to_string).collect()))
}

#[cfg(test)]
mod tests;
