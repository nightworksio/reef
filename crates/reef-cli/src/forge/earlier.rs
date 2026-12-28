//! What an earlier run left on the branch: a run goes on from it, so that
//! nothing on it is translated, or paid for, twice, and what somebody changed
//! there stays.
//!
//! Only a branch that is Reef's is written again: one with a pull request
//! that carries [`MARKER`], open, or merged with everything the branch
//! holds. Any other is left as it is, so that `--branch` naming a branch
//! people work on commits nothing to it.

use std::time::Duration;

use lunarlight_clock::Timer;
use lunarlight_forge::{Error, FileStatus, Kind, PullRequest, State, Update, Which, run};
use lunarlight_http::Http;
use reef_engines::project::Instead;

use super::Upstream;

/// What a pull request of Reef's carries at the end of its text, which the
/// forge shows nothing of.
pub(super) const MARKER: &str = "<!-- reef-translate -->";

/// How often a branch is looked at while the forge brings it up to date, and
/// how long after another.
const LOOKS: usize = 15;
const BETWEEN: Duration = Duration::from_secs(2);

/// Where the branch a run writes stands before it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Earlier {
    /// Whether it is there, and not to be made.
    pub(super) there: bool,
    /// Its open pull request, by its number, and its address.
    pub(super) pull: Option<(u64, String)>,
    /// Each file it holds otherwise than the branch it is merged into.
    pub(crate) holds: Instead,
}

impl Earlier {
    /// `paths` of the checkout, as they are on the branch.
    pub(crate) fn paths(&self, mut paths: Vec<String>) -> Vec<String> {
        paths.retain(|path| !self.holds.contains_key(path));
        let there = self.holds.iter().filter(|(_, held)| held.is_some());
        paths.extend(there.map(|(path, _)| path.clone()));
        paths.sort();
        paths
    }
}

impl Upstream {
    /// Where `branch` stands, whose pull request goes into `base`, or the
    /// branch the Action is on: brought up to date with that where it has an
    /// open one.
    ///
    /// # Errors
    ///
    /// That it is not Reef's, that it conflicts with what it goes into, or
    /// what the forge refused: with nothing translated yet.
    pub(crate) async fn earlier<H: Http, T: Timer>(
        &self,
        http: &H,
        timer: &T,
        branch: &str,
        base: Option<&str>,
    ) -> Result<Earlier, String> {
        let said = |error: Error| format!("the branch `{branch}`: {error}");
        let repository = &self.repository;
        let reading = repository.branch(branch).map_err(said)?;
        let Some(tip) = run(reading, http).await.map_err(said)? else {
            return Ok(Earlier::default());
        };
        let listing = repository.pulls_from(Which::All, branch).map_err(said)?;
        let listed = run(listing, http).await.map_err(said)?;
        let pulls = listed.map(|listed| listed.into_items()).unwrap_or_default();
        let ours = |pull: &&PullRequest| pull.body().is_some_and(|body| body.contains(MARKER));
        let into = base.or(self.on.as_deref());
        let open = |pull: &&PullRequest| pull.state() == State::Open && pull.base() == into;
        if let Some(pull) = pulls.iter().filter(ours).find(open) {
            let into = into.unwrap_or_default();
            self.brought_up_to_date(http, timer, pull.number(), into, (branch, tip.sha()))
                .await?;
            return Ok(Earlier {
                there: true,
                pull: Some((pull.number(), pull.url().to_owned())),
                holds: self.changed_by(http, pull.number(), branch).await?,
            });
        }
        let merged = |pull: &PullRequest| {
            pull.state() == State::Merged && pull.head_sha() == Some(tip.sha())
        };
        if pulls.iter().filter(ours).any(merged) && self.moved_on(http, branch).await? {
            return Ok(Earlier {
                there: true,
                ..Earlier::default()
            });
        }
        Err(format!(
            "the branch `{branch}` is there already, with no pull request of Reef's that a run \
             goes on from, and is left as it is: remove it where it was merged, or name another \
             with `--branch`"
        ))
    }

    /// Moves `branch`, which was merged, to the commit checked out, where that
    /// holds every commit of it: never by force, which could take away what
    /// somebody pushed meanwhile. Answers whether it did.
    async fn moved_on<H: Http>(&self, http: &H, branch: &str) -> Result<bool, String> {
        let said = |error: Error| format!("the branch `{branch}`: {error}");
        let comparing = self.repository.compare(&self.sha, branch).map_err(said)?;
        let compared = run(comparing, http).await.map_err(said)?;
        if compared.is_none_or(|compared| compared.ahead() > 0) {
            return Ok(false);
        }
        let moving = self.repository.move_branch(branch, &self.sha, false);
        run(moving.map_err(said)?, http).await.map_err(said)?;
        Ok(true)
    }

    /// Has the forge merge `into` into the branch of the pull request
    /// `number`, which is at a commit, where it lacks any of it, and waits
    /// until it did.
    async fn brought_up_to_date<H: Http, T: Timer>(
        &self,
        http: &H,
        timer: &T,
        number: u64,
        into: &str,
        (branch, tip): (&str, &str),
    ) -> Result<(), String> {
        if self.holds_all(http, into, branch).await? {
            return Ok(());
        }
        let said = |error: Error| {
            if error.kind() == Kind::Conflict.name() {
                format!(
                    "`{branch}` conflicts with `{into}`, and is left as it is: settle that in its \
                     pull request, and run again"
                )
            } else {
                format!("`{branch}` cannot be brought up to date with `{into}`: {error}")
            }
        };
        let updating = self.repository.update_branch(number, Update::Merge, tip);
        run(updating.map_err(said)?, http).await.map_err(said)?;
        for _ in 0..LOOKS {
            timer.sleep(BETWEEN).await;
            if self.holds_all(http, into, branch).await? {
                return Ok(());
            }
        }
        Err(format!(
            "the forge has not brought `{branch}` up to date with `{into}` yet; run again"
        ))
    }

    /// Whether `branch` holds every commit of `into`.
    async fn holds_all<H: Http>(&self, http: &H, into: &str, branch: &str) -> Result<bool, String> {
        let said = |error: Error| format!("`{branch}` compared with `{into}`: {error}");
        let comparing = self.repository.compare(into, branch).map_err(said)?;
        let compared = run(comparing, http).await.map_err(said)?;
        Ok(compared.and_then(|compared| compared.behind()) == Some(0))
    }

    /// What `branch` holds of each file the pull request `number` changes:
    /// nothing of one it removed.
    async fn changed_by<H: Http>(
        &self,
        http: &H,
        number: u64,
        branch: &str,
    ) -> Result<Instead, String> {
        let said = |error: Error| format!("the files `{branch}` changes: {error}");
        let listing = self.repository.changed_files(number).map_err(said)?;
        let listed = run(listing, http).await.map_err(said)?;
        let listed = listed
            .filter(|listed| listed.whole())
            .ok_or_else(|| format!("the forge does not list every file `{branch}` changes"))?;
        let mut holds = Instead::new();
        for file in listed.items() {
            if let Some(previous) = file.previous() {
                holds.entry(previous.to_owned()).or_default();
            }
            let path = file.path();
            let held = if file.status() == FileStatus::Removed {
                None
            } else {
                let said = |error: Error| format!("{path} on `{branch}`: {error}");
                let reading = self.repository.file(branch, path).map_err(said)?;
                let found = run(reading, http).await.map_err(said)?;
                found.map(|found| found.content().to_vec())
            };
            holds.insert(path.to_owned(), held);
        }
        Ok(holds)
    }
}

#[cfg(test)]
mod tests;
