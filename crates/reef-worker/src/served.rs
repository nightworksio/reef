//! The application a Worker serves, over whatever database and client it is
//! handed: what `reef serve` puts together, with a branch for its checkout.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use lunarlight_clock::{Clock, SystemClock, Timer};
use lunarlight_crypto_rustcrypto::RustCrypto;
use lunarlight_egress::{Egress, Outward, Policy, Resolver};
use lunarlight_files_forge::BranchFiles;
use lunarlight_http::Http;
use lunarlight_mailer::Ways;
use lunarlight_moth::App;
use lunarlight_port::poll_once;
use lunarlight_queue::SqlQueue;
use lunarlight_rand::SystemRandom;
use lunarlight_store::{CurrentKv, CurrentSql, SqlKv};
use reef_auth::{Gate, Log, Ports};
use reef_config::Config;
use reef_engines::{DynEngine, Unbuilt};
use reef_server::{Server, Store, Writing};

use crate::told::{At, Settings, Told};
use crate::{Branch, pages};

/// The jobs a request queues, kept in the Worker's database.
pub type Jobs = SqlQueue<CurrentSql, SystemClock>;

/// How long a job is its poll's own before another may take it: as long as
/// Cloudflare lets one firing of a cron trigger run, so that none is done
/// twice at once.
const HELD: Duration = Duration::from_mins(15);

/// What the state is kept under in the database.
const STORE: &str = "reef";

/// The application, and the queue of its jobs, for the host to poll.
pub struct Served {
    /// The application: the API, the sign-in, the editor's pages and `/health`.
    pub app: App<Server>,
    /// The jobs.
    pub jobs: Arc<Jobs>,
}

/// `policy` as a Worker can keep it: `fetch` looks each name up by itself, so
/// the host a URL spells is judged, and not where its name leads. Cloudflare's
/// network, and none of the project's, is what a Worker is inside of.
#[must_use]
pub fn outward(policy: Policy) -> Policy {
    match policy.outward {
        Outward::Only => policy.outward(Outward::NamesUnchecked),
        _ => policy,
    }
}

/// What `work` comes to, which waits for nothing: a runtime builds an
/// application in a call that cannot wait.
fn at_once<T>(work: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    match poll_once(work) {
        Poll::Ready(done) => done,
        Poll::Pending => Err("the Worker waited for something as it was built".to_owned()),
    }
}

/// `why`, as what stops the Worker.
fn stopped(why: impl fmt::Display) -> String {
    why.to_string()
}

impl Told {
    /// The application over `sql`, asking the forge, the engines, the mail's
    /// service and the providers through the client `network` makes for the
    /// policy each is held to. `log` is told what does not work, an engine that
    /// is served without among it.
    ///
    /// Nothing is asked of any of them here: the database's tables are made as
    /// the application starts.
    ///
    /// # Errors
    ///
    /// A setting that is missing or wrong, by its name and never by its value.
    pub fn served<H, R, E>(
        self,
        sql: CurrentSql,
        network: impl Fn(Policy) -> Result<Egress<H, R>, E>,
        log: Log,
    ) -> Result<Served, String>
    where
        H: Http + Send + 'static,
        R: Resolver + Timer + Clock + Send + 'static,
        E: fmt::Display,
    {
        at_once(self.made(sql, network, log))
    }

    async fn made<H, R, E>(
        self,
        sql: CurrentSql,
        network: impl Fn(Policy) -> Result<Egress<H, R>, E>,
        log: Log,
    ) -> Result<Served, String>
    where
        H: Http + Send + 'static,
        R: Resolver + Timer + Clock + Send + 'static,
        E: fmt::Display,
    {
        let mail = network(Policy::STANDARD).map_err(stopped)?;
        let settings = self.settings(Ways::api(mail), &log).await?;
        let Settings {
            url,
            key,
            at,
            outbox,
            providers,
        } = settings;
        let space = self.space();
        let kv = Arc::new(SqlKv::new(sql.clone(), STORE));
        let jobs = SqlQueue::new(sql, SystemClock, HELD).map_err(stopped)?;
        let jobs = Arc::new(jobs);

        let old = self.get(reef_auth::OLD_KEYS).unwrap_or_default();
        let (signing, keys) = reef_auth::keys(key.expose(), old).map_err(stopped)?;
        let ports = Ports {
            url,
            space: space.clone(),
            kv: Arc::new(CurrentKv::new(Arc::clone(&kv))),
            clock: Arc::new(SystemClock),
            random: Arc::new(SystemRandom),
            signing,
            keys,
            signer: Arc::new(RustCrypto::new(SystemRandom)),
            verifier: Arc::new(RustCrypto::new(SystemRandom)),
            outbox: outbox.unwrap_or_else(reef_auth::unmailed),
            mail: reef_auth::letter().map_err(stopped)?,
        };
        let gate = Gate::new(&self.config, ports).map_err(stopped)?;
        let reaches = reef_auth::reaches(&self.config, providers, &network).map_err(stopped)?;
        let gate = gate.reach(&self.config, reaches, Arc::clone(&log));
        let gate = gate.await.map_err(stopped)?;

        let own = self.own();
        let secrets = reef_engines::given(&self.config, &|name| self.get(name), &own)?;
        let redactor = reef_engines::redactor(&self.config, &secrets, own);
        let redactor = redactor.await.map_err(stopped)?;
        let (built, unbuilt) = if self.config.budget.is_some() {
            (BTreeMap::new(), unheld(&self.config))
        } else {
            reef_engines::build(&self.config, &secrets, &network).await
        };
        for why in unbuilt {
            log(&why.to_string());
        }
        let boxed = |engine| Box::new(engine) as Box<dyn DynEngine + Send>;
        let built = built.into_iter().map(|(id, engine)| (id, boxed(engine)));
        let engines: BTreeMap<_, _> = built.collect();

        let forge = network(Policy::STANDARD).map_err(stopped)?;
        let files = Arc::new(branch(at, &self.config.publish.title, forge)?);
        let queues = reef_server::queues(&space).map_err(stopped)?;
        let server = Server {
            checkout: Arc::new(Branch::new(Arc::clone(&files), self.config.clone(), log)),
            files,
            clock: Arc::new(SystemClock),
            csrf: gate.csrf(),
            pushes: queues.pushes,
            retranslations: queues.retranslations,
            sender: Arc::clone(&jobs) as _,
            random: Arc::new(SystemRandom),
            engines,
            redactor,
            spent: reef_engines::Spent::default(),
            cache: reef_engines::InMemory::default(),
            code: None,
            store: Some((Arc::clone(&kv) as Store, space)),
            names: Some(Arc::new(gate.names())),
            writing: Writing::apart(),
            config: self.config,
        };
        let app = reef_server::app(server, None).map_err(stopped)?;
        let app = gate.guard(app).map_err(stopped)?;
        // Signing in is one of them, so they are answered to anybody.
        let app = reef_server::pages::on(app, pages::FILES).map_err(stopped)?;
        let app = app.get("/health", || async { "ok" }).map_err(stopped)?;
        let laid = Arc::clone(&jobs);
        let app = app
            .starting("the store", async move { kv.lay_out().await })
            .starting("the jobs", async move { laid.lay_out().await });
        Ok(Served { app, jobs })
    }
}

/// Every engine of `config`, left out as nothing here holds it to
/// `[context.budget]`. Cloudflare runs a Worker in many isolates and drops each
/// as it likes, so what one counts is no count of what the Worker spent, and a
/// budget would look like a cap and be none.
fn unheld(config: &Config) -> Vec<Unbuilt> {
    let left = config.engines.keys().map(|engine| Unbuilt {
        engine: engine.clone(),
        why: "a Worker cannot hold it to `[context.budget]`; take the budget out and cap the key \
              at its service, or run Reef as `container`"
            .to_owned(),
    });
    left.collect()
}

/// The files of the project at `at`, each edit committed with `message`.
fn branch<H: Http>(at: At, message: &str, http: H) -> Result<BranchFiles<H>, String> {
    let files = BranchFiles::new(at.repository, &at.branch, http).map_err(stopped)?;
    let files = files.message(message).map_err(stopped)?;
    Ok(match at.directory {
        Some(directory) => files.below(&directory),
        None => files,
    })
}

#[cfg(test)]
mod tests;
