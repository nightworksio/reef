//! `reef translate`: every message that needs a translation, asked of its
//! route and written back, in place or into a branch and a pull request.

use std::collections::BTreeMap;
use std::convert::identity;
use std::fs;
use std::path::Path;

use lunarlight_clock::{SystemClock, Timer};
use lunarlight_egress::Policy;
use lunarlight_egress_reqwest::{SystemResolver, client};
use lunarlight_files_std::Directory;
use lunarlight_http::Http;
use lunarlight_redact::Redactor;
use lunarlight_secret::{EnvSecrets, Secret, Secrets};
use lunarlight_shown::Shown;
use reef_config::Config;
use reef_context::{Code, Scanned};
use reef_engines::project::{self, Answers, Asked, Instead, Plan, Project, Translated};
use reef_engines::{Human, Run};
use reef_model::{ContextLevel, Locale};

use crate::forge::{Delivered, Earlier, Upstream};
use crate::report;
use crate::walk;

/// How it is used.
pub(crate) const USAGE: &str = "usage: reef translate [--config <file>] \
                                [--locale <tag>[,<tag>…]] [--engine <id>] [--level <0-3>] \
                                [--outdated] [--dry-run] [--into files|branch|pull] \
                                [--pull-request] [--branch <name>] [--base <branch>]";

/// What the process was started with besides its arguments.
#[derive(Debug, Clone, Default)]
pub(crate) struct Environment {
    /// Its variables, by name.
    pub(crate) vars: BTreeMap<String, String>,
}

impl Environment {
    /// The variable `name`, where it is set to something.
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.vars
            .get(name)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }
}

/// Where what a run translated goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Into {
    /// Into the files of the checkout, in place: the preset.
    #[default]
    Files,
    /// Into a branch, through the forge's API: a new one, or the one an
    /// earlier run opened a pull request of.
    Branch,
    /// Into a branch, and a pull request of it.
    Pull,
}

impl Into {
    /// Whether a pull request of the branch is opened, or brought up to date.
    const fn pulls(self) -> bool {
        matches!(self, Self::Pull)
    }
}

/// What `reef translate` was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) asked: Asked,
    pub(crate) into: Into,
    /// The branch, for `branch` and `pull`.
    pub(crate) branch: Option<String>,
    /// The branch a pull request is to be merged into.
    pub(crate) base: Option<String>,
    /// Whether it says what it would ask, and asks and writes nothing.
    pub(crate) dry_run: bool,
    /// The configuration, from the project's root, where it is not
    /// `reef.toml`.
    pub(crate) config: Option<String>,
}

/// The options `arguments` give.
///
/// # Errors
///
/// An option that is not one, or one without its value or with a value it
/// does not take.
pub(crate) fn options(arguments: &[&str]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut rest = arguments.iter().copied();
    while let Some(argument) = rest.next() {
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (argument, None),
        };
        let mut value = || {
            inline
                .or_else(|| rest.next())
                .map(str::to_owned)
                .ok_or_else(|| format!("`{name}` needs a value"))
        };
        match name {
            "--locale" => options.asked.locales.extend(locales(&value()?)?),
            "--engine" => options.asked.engine = Some(value()?),
            "--level" => {
                let level = value()?;
                let level = level
                    .parse::<u8>()
                    .map_err(|_| format!("`{level}` is no context level; write 0, 1, 2 or 3"))
                    .and_then(ContextLevel::try_from)?;
                options.asked.level = Some(level);
            }
            "--into" => {
                options.into = match value()?.as_str() {
                    "files" => Into::Files,
                    "branch" => Into::Branch,
                    "pull" => Into::Pull,
                    other => {
                        return Err(format!(
                            "`{other}` is not where a run writes; write `files`, `branch` or `pull`"
                        ));
                    }
                };
            }
            "--config" => options.config = Some(value()?),
            "--branch" => options.branch = Some(value()?),
            "--base" => options.base = Some(value()?),
            "--outdated" | "--dry-run" | "--pull-request" if inline.is_some() => {
                return Err(format!("`{name}` takes no value"));
            }
            "--outdated" => options.asked.outdated = true,
            "--dry-run" => options.dry_run = true,
            // As the GitHub Action says it.
            "--pull-request" => options.into = Into::Pull,
            other => return Err(format!("`{other}` is not an option of reef translate")),
        }
    }
    Ok(options)
}

/// The languages `value` names, separated by commas.
///
/// # Errors
///
/// One that is no language tag.
pub(crate) fn locales(value: &str) -> Result<Vec<Locale>, String> {
    let tags = value.split(',').filter(|tag| !tag.is_empty());
    tags.map(|tag| {
        tag.parse()
            .map_err(|error| format!("`{tag}` is no language tag: {error}"))
    })
    .collect()
}

/// Runs `reef translate` with `arguments` on the project at `root`, and
/// answers its exit code and what there is to say.
pub(crate) fn translate(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> (u8, String) {
    let options = match options(arguments) {
        Ok(options) => options,
        Err(error) => return (2, format!("reef translate: {}\n{USAGE}", Shown(&error))),
    };
    // Read before the runtime starts, so no file is read blocking a task.
    let file = options.config.as_deref().unwrap_or("reef.toml");
    let text = match fs::read_to_string(root.join(file)) {
        Ok(text) => text,
        Err(error) => {
            return stopped(format!(
                "{file} cannot be read: {error}; `reef init` writes one"
            ));
        }
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(prefixed("no runtime"))
        .map_err(stopped);
    runtime.map_or_else(identity, |runtime| {
        runtime.block_on(run(root, &options, &text, environment))
    })
}

/// A run stopped before it asked anything, and `what` stopped it, in one
/// line: `what` may hold a project's text, such as a path or an engine's
/// id, so each control character in it is written as its escape, and none
/// can start a line of its own.
fn stopped(what: impl std::convert::Into<String>) -> Stop {
    let what: String = what.into();
    (2, format!("reef translate: {}", Shown(&what)))
}

/// A run stopped by the mistakes of `reef.toml`, each on a line of its own
/// and escaped as [`stopped`] escapes one.
fn mistaken(errors: &reef_config::Errors) -> Stop {
    (2, format!("reef translate: {}", mistakes(errors)))
}

/// The mistakes of `reef.toml`, each on a line of its own, with each control
/// character written as its escape.
pub(crate) fn mistakes(errors: &reef_config::Errors) -> String {
    let file = &errors.file;
    let lines: Vec<String> = errors
        .mistakes
        .iter()
        .map(|mistake| reef_config::Errors::new(file, vec![mistake.clone()]).to_string())
        .map(|line| Shown(&line).to_string())
        .collect();
    lines.join("\n")
}

/// What makes an error into what is said of it, after `what`.
pub(crate) fn prefixed<E: std::fmt::Display>(what: &'static str) -> impl FnOnce(E) -> String {
    move |error| format!("{what}: {error}")
}

/// What stops a run before it asks anything: the exit code and why.
type Stop = (u8, String);

async fn run(
    root: &Path,
    options: &Options,
    text: &str,
    environment: &Environment,
) -> (u8, String) {
    let forge = client(Policy::STANDARD).map_err(prefixed("no client"));
    let http = match forge.map_err(stopped) {
        Ok(http) => http,
        Err(stop) => return stop,
    };
    let timer = SystemResolver::within(Policy::STANDARD.connect.get());
    match ran(root, options, text, environment, (&http, &timer)).await {
        Ok(said) | Err(said) => said,
    }
}

/// The run, which reaches the forge through `http` and waits for it on
/// `timer`.
async fn ran<H: Http, T: Timer>(
    root: &Path,
    options: &Options,
    text: &str,
    environment: &Environment,
    (http, timer): (&H, &T),
) -> Result<Stop, Stop> {
    let file = options.config.as_deref().unwrap_or("reef.toml");
    let config = reef_config::read(file, text).map_err(|errors| mistaken(&errors))?;
    let config = options.asked.narrow(&config).map_err(stopped)?;
    let paths = walk::files(root, &config);
    let files = Directory::new(root);
    let forge = match options.into {
        Into::Files => None,
        Into::Branch | Into::Pull => {
            let all = EnvSecrets::from_vars(environment.vars.clone());
            Some(Upstream::of(environment, &all).await.map_err(stopped)?)
        }
    };
    let named = || forge.as_ref().map(Upstream::branch);
    let branch = options.branch.clone().or_else(named).unwrap_or_default();
    let base = options.base.as_deref();
    // To look at the branch may bring it up to date, which a dry run does not.
    let earlier = match &forge {
        Some(forge) if !options.dry_run => {
            let earlier = forge.earlier(http, timer, &branch, base);
            earlier.await.map_err(stopped)?
        }
        _ => Earlier::default(),
    };
    let paths = walk::untested(root, &config, earlier.paths(paths));
    let tokens = tokens(forge.as_ref(), environment);
    let secrets = engine_secrets(&config, environment, &tokens).map_err(stopped)?;
    let redactor = redactor(&config, &secrets, tokens).await.map_err(stopped)?;
    let scanned = options
        .asked
        .wants_code(&config)
        .then(|| scan(root, &config, &paths));
    let project = Project {
        config: &config,
        files: &files,
        paths: &paths,
        code: scanned
            .as_ref()
            .map(|scanned| scanned as &(dyn Code + Sync)),
    };
    let plan = project::plan_over(
        &project,
        &earlier.holds,
        &options.asked,
        &redactor,
        &SystemClock,
    )
    .await
    .map_err(|error| stopped(error.to_string()))?;
    if options.dry_run {
        return Ok((0, report::planned(&plan)));
    }
    let (translated, said) = asked(&config, (&files, &earlier.holds), &secrets, &redactor, plan)
        .await
        .map_err(stopped)?;
    let delivered = match &forge {
        None => Delivered::Files(project::apply(&files, &translated.files).await),
        Some(forge) => {
            let pull = options.into.pulls();
            let pull = pull.then(|| Upstream::text(&translated, &redactor, &said));
            forge
                .deliver(http, &translated.files, (&branch, &earlier), base, pull)
                .await
        }
    };
    let report = said.finish(
        &translated,
        &delivered,
        environment.get("GITHUB_ACTIONS").is_some(),
    );
    Ok(report)
}

/// Asks the engines for every job of `plan`, and answers what came of it,
/// with the cache's new lines among the files to write, and what the run
/// has to say so far.
async fn asked(
    config: &Config,
    (files, instead): (&Directory, &Instead),
    secrets: &EnvSecrets,
    redactor: &Redactor,
    plan: Plan,
) -> Result<(Translated, report::Said), String> {
    let (engines, unbuilt) =
        reef_engines::build(config, secrets, lunarlight_egress_reqwest::client).await;
    let answers = Answers::read_over(files, instead).await?;
    let human = Human::default();
    let run = Run::new(&engines, &human, answers.cache(), config);
    let done = run.translate(plan.jobs()).await;
    let said = report::Said::new(&plan, &unbuilt, run.spent(), redactor);
    let mut translated = plan.finish(config, done, &SystemClock);
    translated.files.extend(answers.added());
    Ok((translated, said))
}

/// What everything sent to an engine or the forge passes: the rules that
/// ship, and every key this run holds, so that none is sent anywhere it
/// was not meant for.
pub(crate) async fn redactor(
    config: &Config,
    secrets: &EnvSecrets,
    tokens: Vec<String>,
) -> Result<Redactor, String> {
    let mut known: Vec<Secret<String>> = Vec::new();
    for engine in config.engines.values() {
        if let Some(variable) = &engine.variable
            && let Ok(key) = secrets.get(variable).await
        {
            known.push(key);
        }
    }
    known.extend(tokens.into_iter().map(Secret::new));
    Redactor::builder()
        .known(known)
        .build()
        .map_err(prefixed("the redactor cannot be made"))
}

/// The variables that hold a forge's or a runner's token, as GitHub, its
/// `gh` CLI and its runner name them: their values are never an engine's,
/// and are withheld from everything Reef sends.
const TOKENS: &[&str] = &[
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
    "ACTIONS_ID_TOKEN_REQUEST_TOKEN",
    "ACTIONS_RUNTIME_TOKEN",
];

/// The forge tokens of this run: the one a branch is made with, where
/// there is one, and the value of each of [`TOKENS`] that is set.
pub(crate) fn tokens(forge: Option<&Upstream>, environment: &Environment) -> Vec<String> {
    let handed = forge.map(|forge| forge.token().expose().clone());
    let found = TOKENS.iter().filter_map(|name| environment.get(name));
    handed.into_iter().chain(found.map(str::to_owned)).collect()
}

/// The secrets of the engines: the variables the configured engines name,
/// and no other, so that a `reef.toml` cannot hand an engine anything else
/// the environment holds.
///
/// Two things are checked. The variable's name: none that
/// [`reef_config::is_reserved`] says a CI runner or GitHub keeps for
/// itself, which `reef-config` refuses as it reads `reef.toml` and this
/// refuses again. And the value: none that is one of `tokens`, holds one or
/// is a part of one ([`overlaps`]), whatever its variable is called. What is not checked is where a key goes: an
/// engine sends it to the `url` its `reef.toml` gives, and binding a key to
/// its hosts waits on Lunarlight.
///
/// # Errors
///
/// An engine whose variable is reserved, or holds one of `tokens`.
pub(crate) fn engine_secrets(
    config: &Config,
    environment: &Environment,
    tokens: &[String],
) -> Result<EnvSecrets, String> {
    let mut named = BTreeMap::new();
    let engines = config.engines.iter();
    let wanted = engines.filter_map(|(id, engine)| Some((id, engine.variable.as_deref()?)));
    for (id, variable) in wanted {
        if reef_config::is_reserved(variable) {
            let (id, variable) = (Shown(id), Shown(variable));
            return Err(format!(
                "the engine `{id}` names `{variable}` as its key, which the CI runner, GitHub or \
                 `reef serve` keeps for itself; give it a key of its own"
            ));
        }
        if let Some(value) = environment.get(variable) {
            if tokens.iter().any(|token| overlaps(token, value)) {
                let (id, variable) = (Shown(id), Shown(variable));
                return Err(format!(
                    "the engine `{id}` is given the forge's token or the server's own secret, in \
                     `{variable}`, which no engine is sent; give it a key of its own"
                ));
            }
            named.insert(variable.to_owned(), value.to_owned());
        }
    }
    Ok(EnvSecrets::from_vars(named))
}

/// The fewest bytes of a secret that is looked for within another: a shorter
/// one is found in others by chance.
const WITHIN: usize = 8;

/// Whether `one` and `other` are the same secret, or either is a part of the
/// other: a database's password is a part of its address, and a key of a list
/// of them. Nothing at their ends tells two apart.
fn overlaps(one: &str, other: &str) -> bool {
    let (one, other) = (one.trim(), other.trim());
    let (short, long) = if one.len() <= other.len() {
        (one, other)
    } else {
        (other, one)
    };
    short == long || (short.len() >= WITHIN && long.contains(short))
}

/// Where the code of the project at `root` uses each key, and the text of
/// each file that uses one.
pub(crate) fn scan(root: &Path, config: &Config, paths: &[String]) -> Scanned {
    let (index, texts) = index(root, config, paths);
    let usages = index.usages().iter().filter_map(reef_scan::Usage::context);
    Scanned {
        usages: usages.collect(),
        files: texts,
    }
}

/// Every usage the code of the project at `root` has, of the files at
/// `paths` within its roots, and the text of each file that has one.
pub(crate) fn index(
    root: &Path,
    config: &Config,
    paths: &[String],
) -> (reef_scan::Index, BTreeMap<String, String>) {
    let settings = reef_scan::Settings::new(config);
    let mut index = reef_scan::Index::new(&settings);
    let mut texts = BTreeMap::new();
    let wanted = reef_scan::read_in(config, &settings, paths);
    let found = wanted.filter_map(|path| {
        let text = fs::read_to_string(root.join(path)).unwrap_or_default();
        let found = reef_scan::scan(&settings, path, &text)?;
        Some((path, text, found))
    });
    for (path, text, found) in found {
        if !found.usages.is_empty() {
            texts.insert(path.clone(), text);
        }
        index.add(path, found);
    }
    (index, texts)
}

#[cfg(test)]
mod tests;
