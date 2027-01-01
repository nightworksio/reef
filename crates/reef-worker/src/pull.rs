//! The pull request of the branch a Worker commits to, for what its
//! translators changed to be reviewed and merged.
//!
//! One that is open follows its branch by itself, so there is nothing to keep of
//! it: it is opened where the branch brings something, and no other brings it.
//! Whoever opened the one that is there, and whatever they wrote in it, is left
//! as it is.
//!
//! One that was merged or closed at the commit the branch is still at settled
//! what the branch brings, also where it was merged as one new commit, which
//! leaves the branch's own in no other. The next edit is brought by a new one.

use lunarlight_forge::{Error, Kind, Listed, NewPull, State, Which, run};
use lunarlight_http::Http;
use reef_config::Publish;

use crate::keep::{Publisher, said};

/// What a pull request says of itself.
const TEXT: &str = "What was translated in Reef.\n\nEvery edit is a commit of this branch, so what \
                    is translated until this is merged is in it too.";

impl<H: Http> Publisher<H> {
    /// Opens the pull request of the branch into the base of `settings`, or into
    /// the repository's default branch, where it brings what no pull request
    /// did: none of a branch into itself.
    ///
    /// # Errors
    ///
    /// Why it is not opened.
    pub(crate) async fn pull(&self, settings: &Publish) -> Result<(), String> {
        let Self {
            http,
            repository,
            base: head,
            ..
        } = self;
        let into = if let Some(base) = &settings.base {
            base.clone()
        } else {
            let details = run(repository.details(), http).await.map_err(said)?;
            let named = details
                .as_ref()
                .and_then(|details| details.default_branch());
            let none = "the repository names no default branch; set `[publish] base`";
            named.ok_or(none)?.to_owned()
        };
        if into == *head {
            return Ok(());
        }
        let comparing = repository.compare(&into, head).map_err(said)?;
        let compared = run(comparing, http).await.map_err(said)?;
        let compared =
            compared.ok_or_else(|| format!("there is no branch `{into}`; set `[publish] base`"))?;
        if compared.ahead() == 0 {
            return Ok(());
        }
        let tip = run(repository.branch(head).map_err(said)?, http).await;
        let tip = tip.map_err(said)?;
        let tip = tip.as_ref().map(lunarlight_forge::Branch::sha);
        let listing = repository.pulls_from(Which::All, head).map_err(said)?;
        let listed = run(listing, http).await.map_err(said)?;
        let brought = listed
            .map(Listed::into_items)
            .unwrap_or_default()
            .iter()
            .filter(|pull| pull.base() == Some(into.as_str()))
            .any(|pull| pull.state() == State::Open || pull.head_sha() == tip);
        if brought {
            return Ok(());
        }
        let pull = NewPull::new(&settings.title, head, &into).body(TEXT);
        let opening = repository.open_pull(&pull).map_err(said)?;
        run(opening, http).await.map(drop).map_err(refused)
    }
}

/// Why the forge opened none, and what to do where its token may not.
fn refused(error: Error) -> String {
    if error.kind() == Kind::Forbidden.name() {
        format!(
            "{error}; let REEF_FORGE_TOKEN write pull requests, or set `into = \"commit\"` in \
             `[publish]` and open them yourself"
        )
    } else {
        said(error)
    }
}

#[cfg(test)]
mod tests;
