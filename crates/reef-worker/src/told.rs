//! What the Worker is deployed with: `reef.toml`, its variables and its
//! secrets.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use lunarlight_doctor::{Report, Status};
use lunarlight_files::Below;
use lunarlight_forge::{Api, Forge, Limits, Repository, Token, public_api};
use lunarlight_mailer::Ways;
use lunarlight_secret::{EnvSecrets, Secret};
use lunarlight_settings::Reader;
use lunarlight_signin::Outbox;
use reef_auth::Log;
use reef_config::{Backend, Config, Layer, SignIn};
use reef_store::Space;

/// The project's `reef.toml`, whole: the main module of the template puts it
/// among the variables.
pub(crate) const CONFIG: &str = "REEF_TOML";

/// The origin people reach the editor at.
const URL: &str = "REEF_URL";

/// The project's name in a store that serves several.
const PROJECT: &str = "REEF_PROJECT";

/// Which forge the repository is on: `github`, `gitlab` or `forgejo`.
const FORGE: &str = "REEF_FORGE";

/// Its API, where that is not the public one.
const API: &str = "REEF_FORGE_API";

/// The repository, as `owner/name`.
const REPOSITORY: &str = "REEF_REPOSITORY";

/// The branch the project is read from and written to.
const BRANCH: &str = "REEF_BRANCH";

/// The directory of the repository the project is in, where it is not its root.
const DIRECTORY: &str = "REEF_DIRECTORY";

/// The token the branch is read and written with.
const TOKEN: &str = "REEF_FORGE_TOKEN";

/// The variables that hold a secret of the Worker's own, beside those of the
/// providers people sign in at: each value is no engine's under any name, and
/// is withheld from everything an engine is sent.
const OWN: &[&str] = &[
    TOKEN,
    reef_auth::KEY,
    "POSTMARK_TOKEN",
    "RESEND_API_KEY",
    "MAILGUN_API_KEY",
];

/// The variables that hold none.
const PLAIN: &[&str] = &[
    URL,
    PROJECT,
    FORGE,
    API,
    REPOSITORY,
    BRANCH,
    DIRECTORY,
    "MAIL_THROUGH",
    "MAIL_FROM",
    "MAIL_REPLY_TO",
    "MAIL_DOMAIN",
    "MAILGUN_DOMAIN",
    "MAILGUN_BASE",
];

/// Where what the Worker is told is written up.
const SETTINGS: &str = "https://github.com/nightworksio/reef/blob/main/.docs/spec/worker.md";

/// The most files and directories of a repository that are listed, and the most
/// bytes of one answer of its forge: GitHub lists a tree in one, of so many
/// entries at most, and cuts a larger one short.
const ENTRIES: usize = 100_000;
const ANSWER: usize = 32 << 20;

/// The most pages those are read in, as a page of the least of the forges holds
/// fifty.
const PAGES: usize = 2_000;

/// Where the Worker keeps its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// A D1 database.
    Database,
    /// A Durable Object.
    Object,
}

/// What the Worker is told.
pub struct Told {
    pub(crate) config: Config,
    vars: BTreeMap<String, String>,
}

/// Its variables hold secrets.
impl fmt::Debug for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Told").finish_non_exhaustive()
    }
}

/// Where the project is on its forge.
pub(crate) struct At {
    pub(crate) repository: Repository,
    pub(crate) branch: String,
    pub(crate) directory: Option<Below>,
}

impl Told {
    /// What `variable` answers of each name the Worker reads: a variable or a
    /// secret, where there is one.
    ///
    /// # Errors
    ///
    /// `reef.toml` is not there or does not read, is of another layer, or asks
    /// for what a Worker cannot serve, each as `reef doctor` says it.
    pub fn read(variable: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        let text = variable(CONFIG).ok_or_else(|| {
            format!("{CONFIG} is not set: deploy the Worker with the project's reef.toml")
        })?;
        let config = reef_config::read(FILE, &text).map_err(|errors| errors.to_string())?;
        served(&config, &text)?;
        let names = names(&config).into_iter();
        let vars = names.filter_map(|name| Some((name.to_owned(), variable(name)?)));
        let vars = vars.filter(|(_, value)| !value.is_empty()).collect();
        Ok(Self { config, vars })
    }

    /// Where its state is kept.
    #[must_use]
    pub fn kept(&self) -> Kept {
        match self.config.store.backend(Layer::Serverless) {
            Backend::DurableObject => Kept::Object,
            _ => Kept::Database,
        }
    }

    /// Where the project's records are in its store.
    pub(crate) fn space(&self) -> Space {
        Space::new(self.get(PROJECT).unwrap_or("default"))
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    /// Every secret of the Worker's own.
    pub(crate) fn own(&self) -> Vec<String> {
        let several = self.get(reef_auth::OLD_KEYS).unwrap_or_default().split(',');
        let several = several.map(str::trim).filter(|key| !key.is_empty());
        let providers = SignIn::PROVIDED.into_iter().filter_map(SignIn::secret);
        let single = OWN.iter().copied().chain(providers);
        let single = single.filter_map(|name| self.get(name));
        single.chain(several).map(str::to_owned).collect()
    }
}

/// The name `reef.toml` is called by where it is said of.
const FILE: &str = "reef.toml";

/// The name of each variable and secret that a Worker of `config` reads.
fn names(config: &Config) -> Vec<&str> {
    let mut names = Vec::new();
    for engine in config.engines.values() {
        names.extend(engine.variable.as_deref());
    }
    names.extend(OWN);
    names.extend(PLAIN);
    names.push(reef_auth::OLD_KEYS);
    for way in SignIn::PROVIDED {
        names.extend(way.secret());
    }
    names
}

/// That a Worker serves all that `config`, read from `text`, asks for.
fn served(config: &Config, text: &str) -> Result<(), String> {
    if config.layer != Layer::Serverless {
        return Err(format!(
            "`layer` in `[project]` is `{}`, and a Worker is `serverless`: set it, and `reef \
             doctor` says what that layer does not serve",
            config.layer.name()
        ));
    }
    let mut report = Report::new("reef-worker");
    reef_config::served(FILE, text, config, Layer::Serverless, &mut report);
    reef_store::check(FILE, config, &mut report);
    let findings = report
        .checks()
        .iter()
        .map(lunarlight_doctor::Checked::finding);
    let failed = findings.filter(|finding| finding.status() == Status::Fail);
    let failed: Vec<String> = failed
        .map(|finding| {
            let todo = finding.todo().unwrap_or_default();
            format!("{}; {todo}", finding.what())
        })
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join(". "))
    }
}

/// What the Worker's variables and secrets say, each read as what it is.
pub(crate) struct Settings {
    pub(crate) url: String,
    /// The key links are signed with.
    pub(crate) key: Secret<String>,
    pub(crate) at: At,
    /// Where a sign-in link's mail goes, where one is mailed.
    pub(crate) outbox: Option<Outbox>,
    /// The secret of the application at each provider people sign in at.
    pub(crate) providers: BTreeMap<SignIn, Secret<String>>,
}

impl Told {
    /// What the Worker is told of itself, its mail sent through one of `ways`
    /// where `[editor] auth` offers `magic-link`. `log` is told of a mail that
    /// was not sent, and never to whom.
    ///
    /// # Errors
    ///
    /// Each setting that is missing or wrong, by its name.
    pub(crate) async fn settings(&self, ways: Ways, log: &Log) -> Result<Settings, String> {
        let secrets = EnvSecrets::from_vars(self.vars.clone());
        let mut from = Reader::new(&secrets);
        let url = from.needed(URL).await;
        let key = from.needed(reef_auth::KEY).await;
        let forge = from.needed::<String>(FORGE).await;
        let path = from.needed::<String>(REPOSITORY).await;
        let branch = from.needed(BRANCH).await;
        let token = from.needed(TOKEN).await;
        let outbox = if self.config.auth.contains(&SignIn::MagicLink) {
            let outbox = reef_auth::outbox(ways, &mut from, Arc::clone(log));
            outbox.await.map(Some)
        } else {
            Ok(None)
        };
        let mut held = Vec::new();
        let offered = self.config.providers.keys();
        for (way, name) in offered.filter_map(|way| Some((*way, way.secret()?))) {
            held.push((way, from.needed(name).await));
        }
        let held = held.into_iter().map(|(way, secret)| Ok((way, secret?)));
        let read = from.finish(|| {
            let told = (url?, key?, forge?, path?, branch?, token?);
            Ok((told, outbox?, held.collect::<Result<_, _>>()?))
        });
        let ((url, key, forge, path, branch, token), outbox, providers) =
            read.map_err(|error| format!("{error}. What each is: {SETTINGS}"))?;
        let directory = self.get(DIRECTORY).map(below).transpose()?;
        Ok(Settings {
            url,
            key,
            at: At {
                repository: repository(&forge, self.get(API), &path, token)?,
                branch,
                directory,
            },
            outbox,
            providers,
        })
    }
}

/// The repository `path` names on `forge`, asked with `token` at `api`, or at
/// the forge's public one.
pub(crate) fn repository(
    forge: &str,
    api: Option<&str>,
    path: &str,
    token: Secret<String>,
) -> Result<Repository, String> {
    let forge = Forge::named(forge)
        .ok_or_else(|| format!("{FORGE} is none of `github`, `gitlab` and `forgejo`"))?;
    let api = Api::at(forge, api.unwrap_or(public_api(forge)));
    let api = api.map_err(|error| format!("{API}: {error}"))?;
    let api = api.token(Token::Access(token));
    let api = api.map_err(|error| format!("{TOKEN}: {error}"))?;
    let limits = Limits::new().items(ENTRIES).pages(PAGES);
    let api = api.identified("reef").limits(limits.answer(ANSWER));
    let repository = api.repository(path);
    repository.map_err(|error| format!("{REPOSITORY}: {error}"))
}

/// The directory `path` names.
fn below(path: &str) -> Result<Below, String> {
    Below::new(path).map_err(|error| format!("{DIRECTORY}: {error}"))
}

#[cfg(test)]
mod tests;
