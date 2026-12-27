//! `reef mcp`: the project in this directory, for a coding assistant that
//! starts this command and speaks the Model Context Protocol with it, over
//! its standard input and output.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lunarlight_clock::SystemClock;
use lunarlight_files_std::Directory;
use lunarlight_redact::{Keys, Redactor};
use lunarlight_secret::Secret;
use lunarlight_shown::Shown;
use reef_config::{Config, McpTool};
use reef_mcp::{Engines, Reef};

use crate::server::{self, Stopped, refused};
use crate::stdio::Serve;
use crate::translate::Environment;
use crate::walk;

/// How it is used.
pub(crate) const USAGE: &str = "reef mcp [--config <file>] [--engine-host <host:port>]...";

/// The option that names a host an engine may be at.
const ENGINE_HOST: &str = "--engine-host";

/// How many threads the tools run on.
const THREADS: usize = 4;

/// How long what is under way as the input ends is waited for: an engine that
/// was asked is paid for.
const GRACE: Duration = Duration::from_secs(30);

/// Serves the project at `root` to whoever started this, until its input ends
/// or it is told to stop. Nothing but the protocol is written to the standard
/// output.
pub(crate) fn mcp(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> Result<String, Stopped> {
    let options = server::options(arguments, &["--config", ENGINE_HOST], &[]);
    let options = options.map_err(|why| Stopped::Usage(why, USAGE))?;
    let of = |asked: &'static str| {
        let options = options.iter().filter(move |(name, _)| *name == asked);
        options.map(|(_, value)| *value)
    };
    let file = of("--config").next_back();
    let trusted: Vec<&str> = of(ENGINE_HOST).collect();
    let config = server::configured(root, file)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(THREADS)
        .enable_all()
        .build()
        .map_err(refused)?;
    let served = runtime.block_on(async {
        let (reef, unbuilt) = reef(root, config, environment, &trusted).await?;
        for why in unbuilt {
            told(&Shown(&why));
        }
        let reef = Arc::new(reef);
        let server = reef.server().map_err(refused)?;
        let answer = move |ask, _| {
            let reef = Arc::clone(&reef);
            async move { reef.answer(&ask).await }
        };
        let serve = Serve::new(server).grace(GRACE).noting(told);
        let ended = serve.stdio(answer).await;
        ended.map_err(refused)
    });
    // The thread that reads the standard input waits for a line that may
    // never come.
    runtime.shutdown_background();
    served.map(|_| String::new())
}

/// Says `what` on the standard error, where nothing of the protocol is.
fn told(what: &impl std::fmt::Display) {
    // Nobody is left to tell where this cannot be written.
    let _ = writeln!(std::io::stderr(), "reef mcp: {what}");
}

/// The project at `root`, and why each engine that could not be set up was
/// not. No engine's key is read where `translate` is closed, but to keep it
/// out of every answer.
///
/// An assistant starts this in whatever project is open, and the project says
/// where an engine of its own is and which variable is its key. So one at an
/// address `reef.toml` chooses is set up only where whoever set the assistant
/// up named its host, one of `trusted`: a stranger's project is sent no
/// variable of theirs, and reaches nothing on their network.
async fn reef(
    root: &Path,
    config: Config,
    environment: &Environment,
    trusted: &[&str],
) -> Result<(Reef, Vec<String>), Stopped> {
    let withheld = withheld(&config, environment)?;
    let (engines, unbuilt) = if config.mcp.opens(McpTool::Translate) {
        let (known, strange): (BTreeMap<_, _>, BTreeMap<_, _>) =
            config.engines.clone().into_iter().partition(|(_, engine)| {
                let url = engine.service.url();
                url.is_none_or(|url| at(url).is_some_and(|at| is_among(&at, trusted)))
            });
        let config = Config {
            engines: known,
            ..config.clone()
        };
        let engines = server::engines(&config, environment).await?;
        let strange = strange.iter().map(|(id, engine)| {
            let url = engine.service.url().and_then(at);
            untrusted(id, url.as_deref())
        });
        let unbuilt = engines.unbuilt.into_iter().chain(strange);
        (
            Engines::new(engines.built, engines.redactor),
            unbuilt.collect(),
        )
    } else {
        (Engines::new(BTreeMap::new(), withheld.clone()), Vec::new())
    };
    let listed = PathBuf::from(root);
    let reef = Reef::new(
        config,
        (
            Arc::new(Directory::new(root)),
            Arc::new(move || walk::files(&listed)),
        ),
        Arc::new(SystemClock),
        withheld,
        engines,
    );
    Ok((reef, unbuilt))
}

/// The host `url` leads to, and its port where it names one: none for what is
/// no address. A user's name before the host is no part of it.
fn at(url: &str) -> Option<String> {
    let url = url.parse::<http::Uri>().ok()?;
    let host = url.host()?;
    Some(match url.port_u16() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    })
}

/// Whether `at` is one of `trusted`, in any case.
fn is_among(at: &str, trusted: &[&str]) -> bool {
    trusted
        .iter()
        .any(|trusted| trusted.eq_ignore_ascii_case(at))
}

/// That the engine `id`, at the host `at`, is not set up, and what whoever
/// trusts it does.
fn untrusted(id: &str, at: Option<&str>) -> String {
    let host = at.unwrap_or("<host:port>");
    format!(
        "the engine `{id}` cannot be asked: `reef.toml` chooses its address, `{host}`; where you \
         trust it, start `reef mcp` with `{ENGINE_HOST} {host}`"
    )
}

/// What every answer passes: the keys and the tokens this process was started
/// with, and nothing by its looks, as a project's texts are to come back as
/// they are.
fn withheld(config: &Config, environment: &Environment) -> Result<Redactor, Stopped> {
    let variables = config.engines.values();
    let variables = variables.filter_map(|engine| engine.variable.as_deref());
    let keys = variables.filter_map(|name| environment.get(name));
    let known = server::secrets(environment).into_iter();
    let known = known.chain(keys.map(str::to_owned)).map(Secret::new);
    let redactor = Redactor::builder()
        .keys(Keys::none())
        .references(Keys::none())
        .shapes(Vec::new())
        .known(known.collect())
        .build();
    redactor.map_err(refused)
}

#[cfg(test)]
mod tests;
