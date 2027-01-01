//! `reef publish`: the store's messages exported into the catalogs of the
//! repository, through its forge's API, in `store` truth.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use lunarlight_egress::Policy;
use lunarlight_egress_reqwest::client;
use lunarlight_files::{Below, Files as _};
use lunarlight_files_std::Directory;
use lunarlight_http::Http;
use lunarlight_redact::Redactor;
use lunarlight_secret::{EnvSecrets, Secret};
use lunarlight_store::Kv;
use reef_config::{Config, Onto};
use reef_store::{
    CatalogFile, Family, Mode, Published, Sheets, StoreLedger, Stored, catalogs, export,
};
use reef_workflow::{Kept, Ledger as _};

use crate::server::{self, Stopped, refused};
use crate::translate::Environment;
use crate::{database, forge, walk};

/// How it is used.
pub(crate) const USAGE: &str = "reef publish [--config <file>] [--account <login>]";

/// Whom the token GitHub gives a job is of.
const JOB: &str = "github-actions[bot]";

/// The most bytes of a catalog that are read.
const MOST: u64 = 64 << 20;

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
    let sheets = Sheets::new(&kv, space.clone());
    let ledger = StoreLedger::new(&kv, space);
    let exported = exported(root, &config, &sheets, &ledger).await?;
    let paths: Vec<String> = exported.keys().cloned().collect();
    if paths.is_empty() {
        return Err(refused(
            "the store holds no message of the project's catalogs, so there is nothing to \
             publish; `reef import` puts them there. Is REEF_PROJECT the name they were put under?",
        ));
    }
    let mut make = |path: &str, there: Option<&[u8]>| {
        let sheets = exported.get(path);
        made(&config, sheets.into_iter().flatten(), there)
    };
    let account = account.unwrap_or_default();
    let settings = &config.publish;
    let done = reef_store::publish(http, &repository, account, settings, &paths, &mut make).await;
    match done {
        Ok(published) => Ok(said(&published)),
        // A forge may answer with what it was sent.
        Err(error) => Err(refused(redactor.text(&error.to_string()))),
    }
}

/// A sheet of the store, and the file it is exported into.
struct Exported<'c> {
    file: CatalogFile<'c>,
    stored: Stored,
    /// Where its messages stand.
    record: Kept,
    origin: Arc<Origin<'c>>,
}

/// The catalog in the source language a sheet's is of.
struct Origin<'c> {
    file: CatalogFile<'c>,
    /// What it holds in the checkout, which a new file starts from.
    text: String,
    stored: Stored,
}

/// Every sheet the store holds of the catalogs of the project at `root`, by
/// the path of its file. One it holds nothing of is passed over: its file is
/// never emptied.
async fn exported<'c, K: Kv>(
    root: &Path,
    config: &'c Config,
    sheets: &Sheets<K>,
    ledger: &StoreLedger<K>,
) -> Result<BTreeMap<String, Vec<Exported<'c>>>, Stopped> {
    let files = Directory::new(root);
    let mut exported: BTreeMap<String, Vec<Exported<'c>>> = BTreeMap::new();
    for mut family in catalogs(config, &walk::files(root, config)) {
        family.beside(&files).await.map_err(refused)?;
        let Family {
            source,
            translations,
            ..
        } = family;
        let path = Below::new(&source.sheet.path).map_err(refused)?;
        let text = files.read(&path, MOST).await.map_err(refused)?;
        let origin = Arc::new(Origin {
            text: String::from_utf8_lossy(&text.unwrap_or_default()).into_owned(),
            stored: sheets.read(&source.sheet).await.map_err(refused)?,
            file: source.clone(),
        });
        for file in std::iter::once(source).chain(translations) {
            let stored = sheets.read(&file.sheet).await.map_err(refused)?;
            if stored.messages.is_empty() {
                continue;
            }
            let record = ledger.read(&file.sheet).await.map_err(refused)?;
            let origin = Arc::clone(&origin);
            let of = exported.entry(file.sheet.path.clone()).or_default();
            of.push(Exported {
                file,
                stored,
                record,
                origin,
            });
        }
    }
    Ok(exported)
}

/// What a file that holds what is `there` is to hold, with each of `sheets`
/// exported into it.
fn made<'e, 'c: 'e>(
    config: &Config,
    sheets: impl Iterator<Item = &'e Exported<'c>>,
    there: Option<&[u8]>,
) -> Result<Option<Vec<u8>>, String> {
    let there = there.map(|bytes| String::from_utf8(bytes.to_vec()));
    let mut text = there
        .transpose()
        .map_err(|_| "it is not UTF-8 text, which is all Reef writes")?;
    for Exported {
        file,
        stored,
        record,
        origin,
    } in sheets
    {
        let from = text.unwrap_or_else(|| origin.file.start(&origin.text, file));
        let made = export(config, file, &from, (stored, record), &origin.stored);
        text = Some(made.map_err(|error| error.to_string())?);
    }
    Ok(text.map(String::into_bytes))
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
