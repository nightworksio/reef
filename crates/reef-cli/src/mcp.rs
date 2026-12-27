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
use lunarlight_mcp_tokio::Serve;
use lunarlight_redact::{Keys, Redactor};
use lunarlight_secret::Secret;
use lunarlight_shown::Shown;
use lunarlight_stop_tokio::signalled;
use reef_config::{Config, McpTool, Provider, Service};
use reef_mcp::{Engines, Reef};

use crate::server::{self, Stopped, refused};
use crate::translate::Environment;
use crate::walk;

/// How it is used.
pub(crate) const USAGE: &str = "reef mcp [--config <file>] [--engine-host <host:port>]... \
                                [--engine-key <variable>]...";

/// The option that names a host an engine may be at.
const ENGINE_HOST: &str = "--engine-host";

/// The option that names a variable an engine may be given as its key.
const ENGINE_KEY: &str = "--engine-key";

/// How many threads the tools run on.
const THREADS: usize = 4;

/// How long what is under way as the input ends is waited for: an engine that
/// was asked is paid for.
const GRACE: Duration = Duration::from_secs(30);

/// How long a tool that was stopped is waited for: until it next waits, so that
/// a file it is writing is written whole.
const STOPPING: Duration = Duration::from_secs(5);

/// Serves the project at `root` to whoever started this, until its input ends
/// or it is told to stop. Nothing but the protocol is written to the standard
/// output.
pub(crate) fn mcp(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> Result<String, Stopped> {
    let options = server::options(arguments, &["--config", ENGINE_HOST, ENGINE_KEY], &[]);
    let options = options.map_err(|why| Stopped::Usage(why, USAGE))?;
    let of = |asked: &'static str| {
        let options = options.iter().filter(move |(name, _)| *name == asked);
        options.map(|(_, value)| *value)
    };
    let file = of("--config").next_back();
    let trusted = Trusted {
        hosts: of(ENGINE_HOST).collect(),
        keys: of(ENGINE_KEY).collect(),
    };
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
        let stop = signalled().map_err(refused)?;
        // Told to stop, it gives what is under way no grace: nobody is there
        // to read its answer.
        tokio::select! {
            biased;
            () = stop => Ok(()),
            ended = serve.stdio(answer) => ended.map(|_| ()).map_err(refused),
        }
    });
    runtime.shutdown_timeout(STOPPING);
    served.map(|()| String::new())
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
/// variable of theirs, and reaches nothing on their network. Nor is a service
/// sent one that is not usually its key, unless they said that it is.
async fn reef(
    root: &Path,
    config: Config,
    environment: &Environment,
    trusted: &Trusted<'_>,
) -> Result<(Reef, Vec<String>), Stopped> {
    let withheld = withheld(&config, environment)?;
    let (engines, unbuilt) = if config.mcp.opens(McpTool::Translate) {
        let doubts = config.engines.iter().filter_map(|(id, engine)| {
            let why = trusted.doubts(engine)?;
            Some((id.clone(), why))
        });
        let doubts: BTreeMap<_, _> = doubts.collect();
        let engines = config.engines.clone().into_iter();
        let known = engines.filter(|(id, _)| !doubts.contains_key(id)).collect();
        let config = Config {
            engines: known,
            ..config.clone()
        };
        let engines = server::engines(&config, environment).await?;
        let doubted = doubts.into_iter();
        let doubted = doubted.map(|(id, why)| format!("the engine `{id}` cannot be asked: {why}"));
        let unbuilt = engines.unbuilt.into_iter().chain(doubted);
        (
            Engines::new(engines.built, engines.redactor),
            unbuilt.collect(),
        )
    } else {
        (Engines::new(BTreeMap::new(), withheld.clone()), Vec::new())
    };
    let listed = (PathBuf::from(root), config.clone());
    let reef = Reef::new(
        config,
        (
            Arc::new(Directory::new(root)),
            Arc::new(move || walk::files(&listed.0, &listed.1)),
        ),
        Arc::new(SystemClock),
        withheld,
        engines,
    );
    Ok((reef, unbuilt))
}

/// What whoever set the assistant up trusts an engine with.
#[derive(Debug, Clone, Default)]
struct Trusted<'t> {
    /// The addresses one of the project's own may be at.
    hosts: Vec<&'t str>,
    /// The variables that are an engine's key, whatever they are called.
    keys: Vec<&'t str>,
}

impl Trusted<'_> {
    /// Why `engine` is not set up without a word more, and which: none where
    /// it is trusted. Where it is and what it is given are two questions: an
    /// address somebody trusts is not to be given whatever a project names.
    fn doubts(&self, engine: &reef_config::Engine) -> Option<String> {
        if let Some(url) = engine.service.url() {
            let at = at(url);
            let trusted = |at: &String| self.hosts.iter().any(|host| is_at(host, at));
            if !at.as_ref().is_some_and(trusted) {
                let at = at.unwrap_or_else(|| "<host:port>".to_owned());
                return Some(format!(
                    "`reef.toml` chooses its address, `{at}`; where you trust it, start \
                     `reef mcp` with `{ENGINE_HOST} {at}`"
                ));
            }
        }
        let key = engine.variable.as_deref()?;
        if usual(&engine.service).contains(&key) || self.keys.contains(&key) {
            return None;
        }
        Some(format!(
            "`reef.toml` has `{key}` sent to it as its key, which is no usual name of one; where \
             it is that key, start `reef mcp` with `{ENGINE_KEY} {key}`"
        ))
    }
}

/// The variables the key of `service` is usually kept under. Whole names: one
/// that only has the service's in it may be another's, as `AZURE_OPENAI_KEY`
/// is not `OpenAI`'s.
const fn usual(service: &Service) -> &'static [&'static str] {
    match service {
        Service::Deepl => &["DEEPL_KEY", "DEEPL_API_KEY", "DEEPL_AUTH_KEY"],
        Service::Google => &["GOOGLE_TRANSLATE_KEY", "GOOGLE_TRANSLATE_API_KEY"],
        Service::Azure => &["AZURE_TRANSLATOR_KEY", "AZURE_TRANSLATE_KEY"],
        Service::Llm { provider, .. } => match provider {
            Provider::Anthropic => &["ANTHROPIC_API_KEY", "ANTHROPIC_KEY", "CLAUDE_API_KEY"],
            Provider::Openai => &["OPENAI_API_KEY", "OPENAI_KEY"],
            Provider::Mistral => &["MISTRAL_API_KEY", "MISTRAL_KEY"],
            Provider::OpenaiCompatible { .. } => &[],
        },
        Service::Libretranslate { .. } => &[],
    }
}

/// Where `url` leads, as `--engine-host` names it: the host, and the port
/// where it is not the usual one. An address that is not encrypted has its
/// `http://` before it, unless it is of this machine. None for what is no
/// address; a user's name before the host is no part of it.
fn at(url: &str) -> Option<String> {
    let url = url.parse::<http::Uri>().ok()?;
    let host = url.host()?;
    let plain = match url.scheme_str()? {
        "https" => false,
        "http" => true,
        _ => return None,
    };
    let usual = if plain { 80 } else { 443 };
    let port = url.port_u16().filter(|port| *port != usual);
    let port = port.map(|port| format!(":{port}")).unwrap_or_default();
    let here = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    let before = if plain && !here { "http://" } else { "" };
    Some(format!("{before}{host}{port}"))
}

/// Whether `trusted`, as somebody wrote it, is the address `at`, in any case.
fn is_at(trusted: &str, at: &str) -> bool {
    let trusted = trusted.strip_prefix("https://").unwrap_or(trusted);
    trusted.eq_ignore_ascii_case(at)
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
