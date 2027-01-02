//! What `reef edit`, `reef serve` and `reef invite` share: the project read,
//! and the server over it.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::future::ready;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lunarlight_clock::Clock;
use lunarlight_files::DynFiles;
use lunarlight_http::percent::decode;
use lunarlight_moth_tokio::Host;
use lunarlight_redact::Redactor;
use lunarlight_shown::Shown;
use lunarlight_signin::Csrf;
use reef_config::{Config, SignIn};
use reef_engines::DynEngine;
use reef_engines::project::{self, Instead, Uncommitted, Written};
use reef_server::{Checkout, Server, Store, Unlisted, Writing, queues};
use reef_store::{Mode, Space};
use reef_workflow::By;

use crate::translate::{self, Environment, mistakes};
use crate::walk;

/// The configuration, from the project's root, unless `--config` says.
const CONFIG: &str = "reef.toml";

/// The variables of `reef serve` that hold a secret of its own, beside those of
/// the providers people sign in at: each value is no engine's under any name,
/// and is withheld from everything an engine is sent.
const OWN: &[&str] = &[
    "DATABASE_URL",
    "REEF_KEY",
    "SMTP_PASSWORD",
    "POSTMARK_TOKEN",
    "RESEND_API_KEY",
    "MAILGUN_API_KEY",
    "PGPASSWORD",
    "POSTGRES_PASSWORD",
];

/// The variable that holds an address, whose password may be written in it
/// with `%` before what an address does not take.
const ADDRESS: &str = "DATABASE_URL";

/// The variable that holds several, with commas between them.
const OWN_SEVERAL: &str = "REEF_OLD_KEYS";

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
/// where it is not `reef.toml`, for what one person does with its files alone.
///
/// # Errors
///
/// One that cannot be read, or that has a mistake; and one whose truth is
/// in a store, alone or beside the files: several people write there, each
/// signed in and held to their roles, and this has neither the store nor
/// them.
pub(crate) fn configured(root: &Path, file: Option<&str>) -> Result<Config, Stopped> {
    let config = read(root, file)?;
    let truth = match Mode::of(config.truth) {
        Mode::Files => return Ok(config),
        Mode::Store => "store",
        Mode::Hybrid => "hybrid",
    };
    Err(refused(format!(
        "with `truth = \"{truth}\"` the translations are edited in the store, by whoever signed \
         in; run `reef serve` for that, or set `truth = \"files\"` in `[project]`"
    )))
}

/// The configuration of the project at `root`, whatever its truth.
///
/// # Errors
///
/// One that cannot be read, or that has a mistake.
pub(crate) fn read(root: &Path, file: Option<&str>) -> Result<Config, Stopped> {
    let file = file.unwrap_or(CONFIG);
    let text = fs::read_to_string(root.join(file)).map_err(|error| {
        refused(format!(
            "{} cannot be read: {error}; `reef init` writes one",
            Shown(file)
        ))
    })?;
    reef_config::read(file, &text).map_err(|errors| refused(mistakes(&errors)))
}

/// Runs `work` on a runtime of this thread's.
pub(crate) fn blocking<T>(work: impl Future<Output = Result<T, Stopped>>) -> Result<T, Stopped> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime.map_err(refused)?.block_on(work)
}

/// The secrets of `reef serve` itself that `environment` holds: the database's
/// address as it is written, and as it reads, with its password as another
/// variable would hold it.
fn own(environment: &Environment) -> impl Iterator<Item = String> {
    let several = environment.get(OWN_SEVERAL).unwrap_or_default().split(',');
    let several = several.map(str::trim).filter(|key| !key.is_empty());
    let providers = SignIn::PROVIDED.into_iter().filter_map(SignIn::secret);
    let names = OWN.iter().copied().chain(providers);
    let single = names.filter_map(|name| environment.get(name));
    // Read as leniently as a database's client may: a `%` that escapes
    // nothing stands for itself, and hides none of the rest.
    let address = environment.get(ADDRESS);
    let read = address.map(|text| String::from_utf8_lossy(&decode(text)).into_owned());
    single.chain(several).map(str::to_owned).chain(read)
}

/// Every secret this process was started with that is no engine's: the
/// forge's and the runner's tokens, and those of `reef serve`.
pub(crate) fn secrets(environment: &Environment) -> Vec<String> {
    let mut secrets = translate::tokens(None, environment);
    secrets.extend(own(environment));
    secrets
}

/// The engines of a project, as a process that serves it keeps them.
pub(crate) struct Ready {
    /// Each by its id.
    pub(crate) built: BTreeMap<String, Box<dyn DynEngine + Send>>,
    /// Why each that could not be set up was not.
    pub(crate) unbuilt: Vec<String>,
    /// What everything they are sent passes first.
    pub(crate) redactor: Redactor,
}

/// The engines `config` names, with their keys of `environment`.
///
/// # Errors
///
/// An engine given a key that is not its own, as `reef translate` refuses
/// one, and rules of redaction that do not build.
pub(crate) async fn engines(config: &Config, environment: &Environment) -> Result<Ready, Stopped> {
    let tokens = secrets(environment);
    let secrets = translate::engine_secrets(config, environment, &tokens).map_err(refused)?;
    let redactor = reef_engines::redactor(config, &secrets, tokens);
    let redactor = redactor.await.map_err(refused)?;
    let client = lunarlight_egress_reqwest::client;
    let (built, unbuilt) = reef_engines::build(config, &secrets, client).await;
    let boxed = |engine| Box::new(engine) as Box<dyn DynEngine + Send>;
    let built = built.into_iter();
    Ok(Ready {
        built: built.map(|(id, engine)| (id, boxed(engine))).collect(),
        unbuilt: unbuilt.iter().map(ToString::to_string).collect(),
        redactor,
    })
}

/// The project in a directory of the disk, which this process alone writes.
struct Disk {
    root: PathBuf,
    config: Config,
    files: Arc<dyn DynFiles + Send>,
}

impl Checkout for Disk {
    fn paths(&self) -> impl Future<Output = Result<Vec<String>, Unlisted>> + Send {
        ready(Ok(walk::files(&self.root, &self.config)))
    }

    /// None: a file of the disk is at hand.
    fn together(&self, _: &[String]) -> impl Future<Output = Instead> + Send {
        ready(Instead::new())
    }

    async fn commit(&self, written: &[Written], _: &By) -> Result<(), Uncommitted> {
        project::commit(&self.files, written).await
    }
}

/// The server over the project at `root`, which its store knows as `space`,
/// on what `host` hands out: a change is taken from a page `csrf` knows. What
/// people said and did is kept in `store`, where there is one, and so are the
/// messages where that is the project's truth.
///
/// It serves without the engines it could not set up, and answers why for
/// each.
///
/// # Errors
///
/// An engine given a key that is not its own, as `reef translate` refuses
/// one, and rules of redaction that do not build.
pub(crate) async fn over(
    (root, space): (&Path, &Space),
    config: Config,
    environment: &Environment,
    host: &Host,
    csrf: Csrf,
    store: Option<Store>,
) -> Result<(Server, Vec<String>), Stopped> {
    let engines = engines(&config, environment).await?;
    let code = translate::scan(root, &config, &walk::files(root, &config));
    let files: Arc<dyn DynFiles + Send> = Arc::new(host.files(root));
    let queues = queues(space).map_err(refused)?;
    let store = store.map(|store| (store, space.clone()));
    let clock: Arc<dyn Clock + Send> = Arc::new(host.clock());
    let server = Server {
        checkout: Arc::new(Disk {
            root: root.to_owned(),
            config: config.clone(),
            files: Arc::clone(&files),
        }),
        files,
        spent: Arc::new(reef_server::tally::spent(&config, store.as_ref(), &clock)),
        clock,
        csrf,
        pushes: queues.pushes,
        retranslations: queues.retranslations,
        sender: host.queue(),
        random: Arc::new(host.random()),
        engines: engines.built,
        redactor: engines.redactor,
        cache: reef_engines::InMemory::default(),
        code: Some(Arc::new(code)),
        store,
        names: None,
        writing: Writing::default(),
        config,
    };
    Ok((server, engines.unbuilt))
}

#[cfg(test)]
mod tests;
