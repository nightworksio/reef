//! `reef serve`: the editor deployed, with sign-in and a store.
//!
//! What it is run with is in its environment, as `.docs/spec/serve.md` says:
//! `reef.toml` is in git, and holds no secret.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use lunarlight_crypto::SharedKey;
use lunarlight_crypto_rustcrypto::RustCrypto;
use lunarlight_moth_tokio::{Backend, Config as Process, Host};
use lunarlight_rand::SystemRandom;
use lunarlight_secret::{EnvSecrets, Secret};
use lunarlight_settings::Reader;
use lunarlight_shown::Shown;
use lunarlight_signin::{LINK_MARK, LinkMail, Notice, Notices, Outbox, Unsent};
use lunarlight_store::{Current, CurrentKv, Kv};
use lunarlight_token::{Hash, Keys, Signing};
use reef_auth::{Gate, Ports};
use reef_config::{Backend as Kept, Config, Layer, SignIn};
use reef_server::Store;
use reef_store::Space;

use crate::pages;
use crate::server::{self, Stopped, refused};
use crate::translate::Environment;

mod mail;
mod providers;

/// How it is used.
pub(crate) const USAGE: &str = "reef serve [--config <file>]";

/// Where what the environment holds is written up.
const SETTINGS: &str = "https://github.com/nightworksio/reef/blob/main/.docs/spec/serve.md";

/// The origin people reach it at.
const URL: &str = "REEF_URL";

/// The key its links are signed with.
const KEY: &str = "REEF_KEY";

/// The keys it replaced, whose links still open, with commas between them.
const OLD_KEYS: &str = "REEF_OLD_KEYS";

/// The project's name in a store that serves several.
const PROJECT: &str = "REEF_PROJECT";

/// The fewest bytes of a key: what an HMAC of SHA-256 is as strong as.
const FEWEST: usize = 32;

/// The hex digits of a key's hash that name it.
const DIGITS: usize = 8;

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
        let reaches = providers::reaches(&config, secrets)?;
        let gate = gate.reach(&config, reaches, log).await.map_err(refused)?;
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
        let app = reef_server::app(server, None).map_err(refused)?;
        let app = gate.guard(app).map_err(refused)?;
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
    let (signing, keys) = keys(environment)?;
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
        outbox: outbox.unwrap_or_else(|| Outbox::new(Unasked, |_| ())),
        mail: words()?,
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

/// What links are signed with, and what they are read under. A key is named
/// by its hash, so that one replaced is found by its links.
fn keys(environment: &Environment) -> Result<(Signing, Keys), Stopped> {
    let what = "a random text of 32 characters or more that signs links, such as `openssl rand \
                -hex 32` writes";
    let current = required(environment, KEY, what)?;
    let short = |name: &str| {
        refused(format!(
            "{name} is shorter than {FEWEST} characters: {what}"
        ))
    };
    let read = |name: &str, text: &str| {
        if text.len() < FEWEST {
            return Err(short(name));
        }
        let id: String = Hash::of(text).hex().chars().take(DIGITS).collect();
        let key = SharedKey::new(Secret::named(name, text.as_bytes().to_vec()));
        Ok((id, key.map_err(refused)?))
    };
    let (id, key) = read(KEY, current)?;
    let signing = Signing::hmac(&id, key.clone()).map_err(refused)?;
    let mut keys = Keys::new().hmac(&id, key).map_err(refused)?;
    let old = environment.get(OLD_KEYS).unwrap_or_default().split(',');
    for text in old.map(str::trim).filter(|text| !text.is_empty()) {
        let (id, key) = read(OLD_KEYS, text)?;
        keys = keys.hmac(&id, key).map_err(refused)?;
    }
    Ok((signing, keys))
}

/// What a sign-in link's mail says.
fn words() -> Result<LinkMail, Stopped> {
    let text = format!(
        "Follow this link to sign in to the translations:\n\n{LINK_MARK}\n\nIt works once, for \
         fifteen minutes. If you did not ask for it, leave it: nobody is signed in without it.\n"
    );
    LinkMail::new("Sign in to the translations", &text).map_err(refused)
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

/// The sender of a project that mails nobody.
struct Unasked;

impl Notices for Unasked {
    fn send(&self, _: Notice) -> impl Future<Output = Result<(), Unsent>> + Send {
        std::future::ready(Err(Unsent))
    }
}

/// Says `what` on the process's standard error, on one line.
fn log(what: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "reef serve: {}", Shown(what));
}

#[cfg(test)]
mod tests;
