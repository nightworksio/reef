//! `reef serve`: the editor deployed, with sign-in and a store.
//!
//! What it is run with is in its environment, as `.docs/spec/serve.md` says:
//! `reef.toml` is in git, and holds no secret.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use lunarlight_crypto_rustcrypto::RustCrypto;
use lunarlight_moth_tokio::{Backend, Config as Process, Host};
use lunarlight_rand::SystemRandom;
use lunarlight_secret::{EnvSecrets, Secret};
use lunarlight_settings::Reader;
use lunarlight_shown::Shown;
use lunarlight_signin::Outbox;
use lunarlight_store::{Current, CurrentKv, Kv};
use reef_auth::{Gate, KEY, KEY_IS, OLD_KEYS, Ports};
use reef_config::{Backend as Kept, Config, Layer, SignIn};
use reef_server::Store;
use reef_store::Space;

use crate::pages;
use crate::server::{self, Stopped, refused};
use crate::translate::Environment;

mod assistants;
mod mail;

/// How it is used.
pub(crate) const USAGE: &str = "reef serve [--config <file>]";

/// Where what the environment holds is written up.
const SETTINGS: &str = "https://github.com/nightworksio/reef/blob/main/.docs/spec/serve.md";

/// The origin people reach it at.
const URL: &str = "REEF_URL";

/// The project's name in a store that serves several.
const PROJECT: &str = "REEF_PROJECT";

/// Serves the project at `root` until it is told to stop.
pub(crate) fn serve(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> Result<String, Stopped> {
    let options = server::options(arguments, &["--config"], &[]);
    let options = options.map_err(|why| Stopped::Usage(why, USAGE))?;
    let config = server::read(root, options.last().map(|(_, file)| *file))?;
    server::blocking(async {
        let (host, gate, secrets) = opened(&config, environment).await?;
        let reaches = reef_auth::reaches(&config, secrets, lunarlight_egress_reqwest::client);
        let reaches = reaches.map_err(refused)?;
        let gate = gate.reach(&config, reaches, Arc::new(log));
        let gate = gate.await.map_err(refused)?;
        let space = space(environment);
        let store = Arc::new(store(&host).await?) as Store;
        let project = (root, &space);
        let made = server::over(
            project,
            config,
            environment,
            &host,
            gate.csrf(),
            Some(store),
        );
        let (mut server, unbuilt) = made.await?;
        server.names = Some(Arc::new(gate.names()));
        for why in unbuilt {
            log(&why);
        }
        let tools = if server.config.mcp.http {
            Some(assistants::project(root, &server, environment).await?)
        } else {
            None
        };
        let app = reef_server::app(server, None).map_err(refused)?;
        let app = gate.guard(app).map_err(refused)?;
        let app = match &tools {
            Some(reef) => {
                let url = environment.get(URL).unwrap_or_default();
                assistants::on(app, reef, url)?
            }
            None => app,
        };
        // Signing in is one of them, so they are answered to anybody.
        let app = reef_server::pages::on(app, pages::FILES).map_err(refused)?;
        let app = app.get("/health", || async { "ok" }).map_err(refused)?;
        host.serve(app).await.map_err(refused)?;
        Ok(String::new())
    })
}

/// The process's database, the sign-in over it, as `config` and `environment`
/// say, and the secrets of the providers people sign in at, which are not
/// asked anything yet.
pub(crate) async fn opened(
    config: &Config,
    environment: &Environment,
) -> Result<(Host, Gate, Secrets), Stopped> {
    let (process, outbox, secrets) = told(config, environment).await?;
    agreed(config, &process.backend)?;
    let key = required(environment, KEY, KEY_IS)?;
    let old = environment.get(OLD_KEYS).unwrap_or_default();
    let (signing, keys) = reef_auth::keys(key, old).map_err(refused)?;
    let host = Host::open(process).await.map_err(refused)?;
    let ports = Ports {
        url: required(environment, URL, "the origin people reach the editor at")?.to_owned(),
        space: space(environment),
        kv: Arc::new(CurrentKv::new(store(&host).await?)),
        clock: Arc::new(host.clock()),
        random: Arc::new(host.random()),
        signing,
        keys,
        signer: Arc::new(RustCrypto::new(SystemRandom)),
        verifier: Arc::new(RustCrypto::new(SystemRandom)),
        outbox: outbox.unwrap_or_else(reef_auth::unmailed),
        mail: reef_auth::letter().map_err(refused)?,
    };
    let gate = Gate::new(config, ports).map_err(refused)?;
    Ok((host, gate, secrets))
}

/// The store the sign-in, the comments and the history are kept in, and the
/// messages where that is the project's truth, its table made where there is
/// none.
pub(crate) async fn store(host: &Host) -> Result<impl Kv + Current + Send + use<>, Stopped> {
    let kv = host.kv("reef");
    kv.lay_out().await.map_err(refused)?;
    Ok(kv)
}

/// The variable `name`, which says `what`.
fn required<'e>(environment: &'e Environment, name: &str, what: &str) -> Result<&'e str, Stopped> {
    let set = environment.get(name);
    set.ok_or_else(|| refused(format!("{name} is not set: {what}")))
}

pub(crate) fn space(environment: &Environment) -> Space {
    Space::new(environment.get(PROJECT).unwrap_or("default"))
}

/// That `[store] backend` is the kind of database `DATABASE_URL` names, so
/// that neither says one thing and does another.
pub(crate) fn agreed(config: &Config, named: &Backend) -> Result<(), Stopped> {
    let asked = config.store.backend(Layer::Container);
    let agrees = match named {
        Backend::Postgres { .. } => asked == Kept::Postgres,
        _ => asked == Kept::Sqlite,
    };
    if agrees {
        return Ok(());
    }
    Err(refused(
        "`backend` in `[store]` and DATABASE_URL name different stores; `reef serve` keeps its \
         state in `sqlite`, the preset, or `postgres`",
    ))
}

/// The secret of the application at each provider people sign in at.
type Secrets = BTreeMap<SignIn, Secret<String>>;

/// What a process of `environment` is told of itself, of its mail where
/// `[editor] auth` offers `magic-link`, and of each provider it offers, each
/// setting that is missing or wrong named at once.
async fn told(
    config: &Config,
    environment: &Environment,
) -> Result<(Process, Option<Outbox>, Secrets), Stopped> {
    let secrets = EnvSecrets::from_vars(environment.vars.clone());
    let mut from = Reader::new(&secrets);
    let process = Process::read(&mut from).await;
    let outbox = if config.auth.contains(&SignIn::MagicLink) {
        mail::outbox(mail::ways()?, &mut from).await.map(Some)
    } else {
        Ok(None)
    };
    let mut held = Vec::new();
    let asked = config.providers.keys();
    for (way, name) in asked.filter_map(|way| Some((*way, way.secret()?))) {
        held.push((way, from.needed::<Secret<String>>(name).await));
    }
    let held = held.into_iter().map(|(way, secret)| Ok((way, secret?)));
    let settings = from.finish(|| Ok((process?, outbox?, held.collect::<Result<_, _>>()?)));
    settings.map_err(|error| refused(format!("{error}. What each is: {SETTINGS}")))
}

/// Says `what` on the process's standard error, on one line.
fn log(what: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "reef serve: {}", Shown(what));
}

#[cfg(test)]
mod tests;
