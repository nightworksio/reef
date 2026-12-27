//! `reef mcp`: the project in this directory, for a coding assistant that
//! starts this command and speaks the Model Context Protocol with it, over
//! its standard input and output.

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
pub(crate) const USAGE: &str = "reef mcp [--config <file>]";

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
    let options = server::options(arguments, &["--config"], &[]);
    let options = options.map_err(|why| Stopped::Usage(why, USAGE))?;
    let file = options.last().map(|(_, file)| *file);
    let config = server::configured(root, file)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(THREADS)
        .enable_all()
        .build()
        .map_err(refused)?;
    let served = runtime.block_on(async {
        let (reef, unbuilt) = reef(root, config, environment).await?;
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
async fn reef(
    root: &Path,
    config: Config,
    environment: &Environment,
) -> Result<(Reef, Vec<String>), Stopped> {
    let withheld = withheld(&config, environment)?;
    let (engines, unbuilt) = if config.mcp.opens(McpTool::Translate) {
        let engines = server::engines(&config, environment).await?;
        (
            Engines::new(engines.built, engines.redactor),
            engines.unbuilt,
        )
    } else {
        (
            Engines::new(std::collections::BTreeMap::new(), withheld.clone()),
            Vec::new(),
        )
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
