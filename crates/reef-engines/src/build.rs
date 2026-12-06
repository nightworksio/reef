//! The engines `reef.toml` names, each with its key and its egress policy.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use lunarlight_egress::{Egress, Policy, Resolver};
use lunarlight_http::Http;
use lunarlight_secret::Secrets;
use reef_config::{Config, Provider, Service};

use crate::error::EngineError;
use crate::llm::Llm;
use crate::mt::Mt;
use crate::port::{Ask, Engine, Kind};
use crate::proposal::Proposal;

/// Any engine `reef.toml` can name.
#[derive(Debug)]
pub enum Any<C> {
    /// A language model.
    Llm(Llm<C>),
    /// A translation API.
    Mt(Mt<C>),
}

impl<C: Http> Engine for Any<C> {
    fn id(&self) -> &str {
        match self {
            Self::Llm(engine) => engine.id(),
            Self::Mt(engine) => engine.id(),
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::Llm(engine) => engine.kind(),
            Self::Mt(engine) => engine.kind(),
        }
    }

    fn version(&self) -> String {
        match self {
            Self::Llm(engine) => engine.version(),
            Self::Mt(engine) => engine.version(),
        }
    }

    async fn propose(&self, asks: &[Ask<'_>]) -> Vec<Result<Proposal, EngineError>> {
        match self {
            Self::Llm(engine) => engine.propose(asks).await,
            Self::Mt(engine) => engine.propose(asks).await,
        }
    }
}

/// An engine that could not be set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unbuilt {
    /// Its id.
    pub engine: String,
    /// Why, naming the variable its key is read from where that is it, and
    /// never a value.
    pub why: String,
}

impl fmt::Display for Unbuilt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the engine `{}` cannot be asked: {}",
            self.engine, self.why
        )
    }
}

impl std::error::Error for Unbuilt {}

/// The policy an engine's requests are held to: the standard one, for as
/// long as its `timeout`. An engine at a `url` of `reef.toml`'s, such as a
/// `LibreTranslate` or an Ollama on the same machine, may be on the internal
/// network; that URL is the project's, never a stranger's.
#[must_use]
pub fn policy(engine: &reef_config::Engine) -> Policy {
    let policy = Policy {
        total: Duration::from_secs(u64::from(engine.settings.timeout)),
        ..Policy::STANDARD
    };
    match &engine.service {
        Service::Llm {
            provider: Provider::OpenaiCompatible { .. },
            ..
        }
        | Service::Libretranslate { .. } => policy.internal_allowed(),
        _ => policy,
    }
}

/// Every engine `config` names, by its id, with its key read through
/// `secrets` and its requests sent through the client `network` makes for
/// its [`policy`]. An engine that cannot be set up is left out, and said
/// why: a route that names it goes on to the next engine.
pub async fn build<H, R, S, E>(
    config: &Config,
    secrets: &S,
    network: impl Fn(Policy) -> Result<Egress<H, R>, E>,
) -> (BTreeMap<String, Any<Egress<H, R>>>, Vec<Unbuilt>)
where
    H: Http,
    R: Resolver,
    S: Secrets,
    E: fmt::Display,
{
    let mut built = BTreeMap::new();
    let mut unbuilt = Vec::new();
    for (id, engine) in &config.engines {
        let failed = |why: String| Unbuilt {
            engine: id.clone(),
            why,
        };
        let key = match &engine.variable {
            Some(variable) => match secrets.get(variable).await {
                Ok(key) => Some(key),
                Err(error) => {
                    unbuilt.push(failed(format!("its key: {error}")));
                    continue;
                }
            },
            None => None,
        };
        let http = match network(policy(engine)) {
            Ok(http) => http,
            Err(error) => {
                unbuilt.push(failed(format!("its client: {error}")));
                continue;
            }
        };
        let settings = &engine.settings;
        let made = match &engine.service {
            Service::Llm { provider, model } => {
                Some(Any::Llm(Llm::new(id, provider, model, settings, key, http)))
            }
            service => Mt::new(id, service, settings, key, http).map(Any::Mt),
        };
        if let Some(made) = made {
            built.insert(id.clone(), made);
        }
    }
    (built, unbuilt)
}
