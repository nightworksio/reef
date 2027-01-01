//! `reef publish`: the store's messages exported into the catalogs of the
//! repository, through its forge's API, in `store` truth.

use std::path::Path;

use lunarlight_egress::Policy;
use lunarlight_egress_reqwest::client;
use lunarlight_files_std::Directory;
use lunarlight_http::Http;
use lunarlight_redact::Redactor;
use lunarlight_secret::{EnvSecrets, Secret};
use reef_config::Onto;
use reef_store::{Exports, Mode, Published};

use crate::server::{self, Stopped, refused};
use crate::translate::Environment;
use crate::{database, forge, walk};

/// How it is used.
pub(crate) const USAGE: &str = "reef publish [--config <file>] [--account <login>]";

/// Whom the token GitHub gives a job is of.
const JOB: &str = "github-actions[bot]";

/// Publishes what the store of the project at `root` holds, and answers what
/// came of it.
pub(crate) fn publish(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> Result<String, Stopped> {
    let http = client(Policy::STANDARD).map_err(refused)?;
    server::blocking(ran(root, arguments, environment, &http))
}

/// The run, which reaches the forge through `http`.
async fn ran<H: Http>(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
    http: &H,
) -> Result<String, Stopped> {
    let given = server::options(arguments, &["--config", "--account"], &[]);
    let given = given.map_err(|why| Stopped::Usage(why, USAGE))?;
    let last = |wanted| given.iter().rfind(|(name, _)| *name == wanted);
    let config = server::read(root, last("--config").map(|(_, file)| *file))?;
    match Mode::of(config.truth) {
        Mode::Store => {}
        Mode::Files => {
            return Err(refused(
                "in `files` truth the catalogs are the truth, and git publishes them; `reef \
                 publish` exports the store of `store` truth",
            ));
        }
        Mode::Hybrid => {
            return Err(refused(
                "in `hybrid` truth `reef sync` writes the store's changes into the catalogs of \
                 the checkout; commit them, as any other change",
            ));
        }
    }
    let named = last("--account").map(|(_, login)| *login);
    let job = environment.get("GITHUB_ACTIONS").map(|_| JOB);
    let account = named.or(job);
    if account.is_none() && config.publish.into == Onto::Pull {
        return Err(refused(
            "name the account the token is of with `--account`: the pull request it opened \
             before is the one that is brought up to date",
        ));
    }
    let secrets = EnvSecrets::from_vars(environment.vars.clone());
    let forge = forge::repository(environment, &secrets).await;
    let (repository, _) = forge.map_err(refused)?;
    let withheld = server::secrets(environment).into_iter().map(Secret::new);
    let redactor = Redactor::builder().known(withheld.collect()).build();
    let redactor = redactor.map_err(refused)?;
    let (kv, space) = database::opened(&config, environment).await?;
    let (files, walked) = (Directory::new(root), walk::files(root, &config));
    let exports = Exports::read(&config, (&files, &kv, &space), &walked).await;
    let exports = exports.map_err(refused)?;
    let paths = exports.paths();
    if paths.is_empty() {
        return Err(refused(
            "the store holds no message of the project's catalogs, so there is nothing to \
             publish; `reef import` puts them there. Is REEF_PROJECT the name they were put under?",
        ));
    }
    let mut make = |path: &str, there: Option<&[u8]>| exports.make(path, there);
    let account = account.unwrap_or_default();
    let settings = &config.publish;
    let done = reef_store::publish(http, &repository, account, settings, &paths, &mut make).await;
    match done {
        Ok(published) => Ok(said(&published)),
        // A forge may answer with what it was sent.
        Err(error) => Err(refused(redactor.text(&error.to_string()))),
    }
}

/// What there is to say of what was `published`.
fn said(published: &Published) -> String {
    match published {
        Published::Unchanged => {
            "The repository says what the store holds; nothing was committed.".to_owned()
        }
        Published::Committed { branch, commits } => {
            format!("Committed to `{branch}`: {}.", commits.join(", "))
        }
        Published::Pulled {
            branch,
            commits,
            url,
            opened,
        } => {
            let commits = if commits.is_empty() {
                "nothing new".to_owned()
            } else {
                commits.join(", ")
            };
            let pull = if *opened { "opened" } else { "kept" };
            format!("Committed to `{branch}`: {commits}. The pull request is {pull}: {url}")
        }
    }
}

#[cfg(test)]
mod tests;
