//! What a Worker does by itself as its trigger fires.
//!
//! It keeps the store of a project whose truth is in one in step with its
//! branch. A Worker alone reaches its store, so it does by itself, every so
//! many minutes, what the container is told by `reef sync`, `reef import` and
//! `reef publish`.
//!
//! In `hybrid` truth the files and the store are brought together, and what the
//! files are to hold is one commit. The store takes it for agreed only once
//! that commit is made ([`Hybrid::agree`]), so one the forge refused leaves
//! every edit where it was, for the next time.
//!
//! In `store` truth the store takes what the files have and it has not, and what
//! it then holds is published, as `[publish]` says, into the same branch.
//!
//! In `files` and `hybrid` truth the branch is what is edited, and with `into =
//! "pull"` what it brings is in a pull request (`pull`).

use std::error::Error;
use std::sync::Arc;

use lunarlight_clock::Clock;
use lunarlight_files::Below;
use lunarlight_files_forge::BranchFiles;
use lunarlight_forge::{Repository, run};
use lunarlight_http::Http;
use lunarlight_moth::App;
use lunarlight_schedule::Interval;
use lunarlight_shown::Shown;
use reef_auth::Log;
use reef_config::{Config, Onto, Truth};
use reef_engines::project::{Uncommitted, Written};
use reef_server::{Checkout as _, Server, Store, Unlisted};
use reef_store::{Exports, Hybrid, Space};
use reef_workflow::{Ahead, By, Reads as _, Rewritten};

use crate::Branch;
use crate::branch::MOST;

/// What the job is called in the Worker's log.
const JOB: &str = "the files and the store";

/// The most files of one commit. The forge's own most is a hundred, and a file
/// that is taken away may leave another to keep its directory there, as one
/// more keeps two commits apart on GitLab.
const TOGETHER: usize = 49;

/// The branch and the store of a project, and what reaches them.
pub(crate) struct Keeping<H, C> {
    pub(crate) config: Config,
    pub(crate) branch: Arc<Branch<H>>,
    pub(crate) files: Arc<BranchFiles<H>>,
    pub(crate) store: Store,
    pub(crate) space: Space,
    pub(crate) publisher: Publisher<H>,
    pub(crate) clock: C,
    /// Told of what was not brought over, which nobody else is.
    pub(crate) log: Log,
}

/// What a store's messages are published through.
pub(crate) struct Publisher<H> {
    pub(crate) http: H,
    pub(crate) repository: Repository,
    /// The branch the files are read on. What a store holds is published into
    /// it, and what is edited on it goes into another by a pull request.
    pub(crate) base: String,
    /// The directory of the repository the project is in, where it is not its
    /// root.
    pub(crate) directory: Option<String>,
}

/// `app` with the job that keeps the store and the branch in step, and the pull
/// request of the branch: none where there is neither.
pub(crate) fn kept<H, C>(
    app: App<Server>,
    keeping: Keeping<H, C>,
) -> Result<App<Server>, Box<dyn Error>>
where
    H: Http + Send + 'static,
    C: Clock + Send + 'static,
{
    if !keeping.config.is_kept() {
        return Ok(app);
    }
    let every = Interval::minutes(keeping.config.store.syncs_every().into())?;
    let keeping = Arc::new(keeping);
    let job = move |_, _| {
        let keeping = Arc::clone(&keeping);
        async move {
            keeping.run().await;
            Ok::<(), std::io::Error>(())
        }
    };
    Ok(app.schedule(JOB, every, job)?)
}

impl<H: Http + Send, C: Clock> Keeping<H, C> {
    /// Brings the branch and the store together once, and what is on the branch
    /// into a pull request.
    pub(crate) async fn run(&self) {
        let publish = &self.config.publish;
        if self.config.truth != Truth::Files {
            self.stored().await;
        }
        if self.config.truth != Truth::Store
            && publish.into == Onto::Pull
            && let Err(why) = self.publisher.pull(publish).await
        {
            self.say(&format!("the branch has no pull request: {why}"));
        }
    }

    /// Brings the branch and the store together.
    async fn stored(&self) {
        // Why the branch could not be listed is said already.
        let Ok(paths) = self.branch.paths().await.map_err(|Unlisted| ()) else {
            return;
        };
        let read = reef_store::read_by(&self.config, &paths);
        let held = self.branch.together(&read).await;
        let files = Ahead::new(&*self.files, &held);
        if self.config.truth == Truth::Hybrid {
            self.synced(&files, &paths).await;
        } else {
            self.imported(&files, &paths).await;
            self.published(&files, &paths).await;
        }
    }

    /// `hybrid` truth: both sides brought together.
    async fn synced(&self, files: &Ahead<'_, &BranchFiles<H>>, paths: &[String]) {
        let hybrid = Hybrid::new(&self.config, files, &self.store, self.space.clone());
        let gathered = hybrid.gather(paths, &self.clock).await;
        let written: Vec<Written> = gathered.files().iter().map(written).collect();
        for together in written.chunks(TOGETHER) {
            match self.branch.commit(together, &By::Reef).await {
                Ok(()) => {}
                Err(Uncommitted::Changed(path)) => {
                    let path = Shown(&path);
                    self.say(&format!(
                        "`{path}` changed on the branch as it was synced; the next sync reads it \
                         again"
                    ));
                    return;
                }
                // Why is said already.
                Err(Uncommitted::Unwritten { .. }) => return,
            }
        }
        let synced = hybrid.agree(gathered).await;
        for sheet in &synced.sheets {
            let path = Shown(&sheet.sheet.path);
            for (key, why) in &sheet.unwritten {
                let (key, why) = (Shown(key.as_str()), Shown(why));
                self.say(&format!("`{key}` of `{path}` is left as it is: {why}"));
            }
        }
        for (sheet, why) in &synced.failed {
            let (path, why) = (Shown(&sheet.path), Shown(why));
            self.say(&format!("`{path}` ({}) is not synced: {why}", sheet.locale));
        }
    }

    /// `store` truth: what the files have and the store has not put there.
    async fn imported(&self, files: &Ahead<'_, &BranchFiles<H>>, paths: &[String]) {
        let from = (files, &self.store, &self.space);
        let imported = reef_store::import(&self.config, from, paths, &self.clock).await;
        for sheet in &imported.sheets {
            let path = Shown(&sheet.sheet.path);
            for conflict in &sheet.undecided {
                self.say(&format!("not imported of `{path}`: {conflict}"));
            }
        }
        for (sheet, why) in &imported.failed {
            let (path, why) = (Shown(&sheet.path), Shown(why));
            self.say(&format!(
                "`{path}` ({}) is not imported: {why}",
                sheet.locale
            ));
        }
    }

    /// `store` truth: what the store holds published into the branch.
    async fn published(&self, files: &Ahead<'_, &BranchFiles<H>>, paths: &[String]) {
        if let Err(why) = self.publish(files, paths).await {
            self.say(&format!("the store is not published: {why}"));
        }
    }

    async fn publish(
        &self,
        files: &Ahead<'_, &BranchFiles<H>>,
        paths: &[String],
    ) -> Result<(), String> {
        let from = (files, &self.store, &self.space);
        let exports = Exports::read(&self.config, from, paths).await?;
        if !self.changes(&exports, files).await? {
            return Ok(());
        }
        let Publisher {
            http,
            repository,
            base,
            directory,
        } = &self.publisher;
        let settings = reef_config::Publish {
            base: Some(base.clone()),
            ..self.config.publish.clone()
        };
        // The pull request the same account opened before is the one that is kept.
        let account = if settings.into == Onto::Pull {
            let asked = run(repository.api().login(), http).await;
            let why = |error| format!("the forge does not say whose the token is: {error}");
            asked.map_err(why)?.login().to_owned()
        } else {
            String::new()
        };
        let below = directory.as_ref().map(|directory| format!("{directory}/"));
        let below = below.unwrap_or_default();
        let paths = exports.paths().into_iter();
        let paths: Vec<String> = paths.map(|path| format!("{below}{path}")).collect();
        let mut make = |path: &str, there: Option<&[u8]>| {
            exports.make(path.strip_prefix(&below).unwrap_or(path), there)
        };
        let done =
            reef_store::publish(http, repository, &account, &settings, &paths, &mut make).await;
        done.map(drop).map_err(said)
    }

    /// Whether the branch holds otherwise than what is exported: read from what
    /// it was read as, so that one that holds it all is asked nothing more.
    async fn changes(
        &self,
        exports: &Exports<'_>,
        files: &Ahead<'_, &BranchFiles<H>>,
    ) -> Result<bool, String> {
        for path in exports.paths() {
            let at = Below::new(&path).map_err(said)?;
            let there = files.bytes(&at, MOST).await;
            let there = there.map_err(said)?;
            if exports.make(&path, there.as_deref())? != there {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn say(&self, what: &str) {
        (self.log)(what);
    }
}

/// `why`, as the log is told it.
pub(crate) fn said(why: impl std::fmt::Display) -> String {
    why.to_string()
}

/// `file` as a commit of a branch takes it.
fn written(file: &Rewritten) -> Written {
    Written {
        path: file.path.as_str().to_owned(),
        before: file.before.clone().map(String::into_bytes),
        after: file.after.clone().into_bytes(),
    }
}

#[cfg(test)]
mod tests;
