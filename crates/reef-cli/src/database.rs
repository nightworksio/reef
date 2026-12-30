//! The store of a project, as `reef import`, `reef sync` and `reef publish` open it: the one
//! `reef serve` keeps its state in, named by the same variables.

use lunarlight_moth_tokio::{Config as Process, Host};
use lunarlight_secret::EnvSecrets;
use lunarlight_store::Kv;
use reef_config::{Config, Layer};
use reef_store::Space;

use crate::serve;
use crate::server::{Stopped, refused};
use crate::translate::Environment;

/// The store `environment` names for the project `config` configures, and
/// where the project's records are in it.
///
/// # Errors
///
/// The layer's store is not one this process reaches, it is not named or not
/// the kind `[store]` says, or it cannot be opened.
pub(crate) async fn opened(
    config: &Config,
    environment: &Environment,
) -> Result<(impl Kv + use<>, Space), Stopped> {
    match config.layer {
        Layer::Container => {}
        Layer::Serverless => {
            return Err(refused(
                "the `serverless` layer keeps its store on Cloudflare, which only a Worker \
                 reaches; run Reef as `container`",
            ));
        }
        Layer::Actions => {
            return Err(refused(
                "the `actions` layer has no store; set `layer = \"container\"` in `[project]`, \
                 and name its database in DATABASE_URL",
            ));
        }
    }
    let secrets = EnvSecrets::from_vars(environment.vars.clone());
    let process = Process::from_secrets(&secrets).await.map_err(refused)?;
    serve::agreed(config, &process.backend)?;
    let host = Host::open(process).await.map_err(refused)?;
    Ok((serve::store(&host).await?, serve::space(environment)))
}
