//! The Worker's entry: its bindings handed to the application, and nothing
//! decided. It is built for a Worker alone, and `worker.sh` runs it in one.

use std::error::Error;
use std::sync::Arc;

use lunarlight_moth::{Level, Log as _, host_line};
use lunarlight_moth_workers::{Console, Env, Worker, http, serve};
use lunarlight_redact::Redactor;
use lunarlight_store::CurrentSql;
use reef_server::Server;

use crate::{Kept, Served, Told, outward};

/// The binding of the D1 database.
const DATABASE: &str = "REEF_DB";

/// The binding of the Durable Object's namespace, and the one object of it
/// that holds the state.
const OBJECT: &str = "REEF_OBJECT";
const NAMED: &str = "reef";

/// The most batches of jobs one firing of the cron trigger takes on.
const ROUNDS: u32 = 10;

/// Writes `what` on the Worker's console, with every credential withheld.
fn say(level: Level, what: &str) {
    let redactor = Redactor::builder().build().ok();
    let line = format!("reef: {what}");
    Console.write(&host_line(redactor.as_ref(), level, &line));
}

async fn build(env: &Env) -> Result<Worker<Server>, Box<dyn Error>> {
    // The host says that it was not built, and not why.
    let made = made(env).await;
    made.inspect_err(|why| say(Level::Error, &why.to_string()))
}

async fn made(env: &Env) -> Result<Worker<Server>, Box<dyn Error>> {
    let told = Told::read(&|name| env.var(name).ok())?;
    let sql = match told.kept() {
        Kept::Database => CurrentSql::new(env.d1(DATABASE)?),
        Kept::Object => CurrentSql::new(env.object_sql(OBJECT, NAMED)?),
    };
    let network = |policy| http(outward(policy));
    let log = Arc::new(|what: &str| say(Level::Warning, what));
    let Served { app, jobs } = told.served(sql, network, log).await?;
    Ok(Worker::new(app.log(Console)).polling(jobs, ROUNDS))
}

serve!(build);
