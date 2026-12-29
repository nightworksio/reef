//! What a run translated, committed to a branch through the forge's API, and
//! a pull request of it: what the GitHub Action does.
//!
//! The branch is made at the commit the Action checked out, or is the one an
//! [`earlier`] run opened a pull request of, which this one goes on from.
//! Each file is compared with what the branch holds, and changed only where
//! it is what the run read: nothing is overwritten unseen.

mod earlier;

use lunarlight_forge::{
    Api, Change, Forge, MOST_CHANGED, NewPull, PullEdit, Repository, Token, run,
};
use lunarlight_http::Http;
use lunarlight_redact::Redactor;
use lunarlight_secret::{Secret, Secrets};
use reef_engines::project::{Translated, Written};

use crate::report::Said;
use crate::translate::Environment;

pub(crate) use earlier::Earlier;
use earlier::MARKER;

/// GitHub's API, where the Action does not name another.
const GITHUB: &str = "https://api.github.com";

/// Where a run's files went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Delivered {
    /// Into the checkout, in place, but for these, each with why not.
    Files(Vec<(String, String)>),
    /// There was nothing to write.
    Nothing,
    /// Committed to a branch, and in a pull request of it where there is its
    /// address.
    Branch {
        branch: String,
        pull: Option<String>,
    },
    /// Nothing was committed, and why.
    Undelivered(String),
}

/// The repository the GitHub Action runs for, and the commit it checked out.
#[derive(Debug, Clone)]
pub(crate) struct Upstream {
    repository: Repository,
    token: Secret<String>,
    /// The commit the checkout is at, which the branch is made from.
    sha: String,
    /// The branch it is on, which a pull request is merged into.
    on: Option<String>,
}

/// The repository `environment` names, on GitHub or an instance of it, asked
/// with the token of `secrets`, and that token.
///
/// # Errors
///
/// What is not set, or not a repository on a forge.
pub(crate) async fn repository(
    environment: &Environment,
    secrets: &impl Secrets,
) -> Result<(Repository, Secret<String>), String> {
    let path = needed(environment, "GITHUB_REPOSITORY")?;
    let token = secrets.get("GITHUB_TOKEN").await.map_err(|error| {
        format!(
            "GITHUB_TOKEN: {error}; give the step `GITHUB_TOKEN: ${{{{ github.token }}}}`, \
             with `contents: write` and `pull-requests: write`"
        )
    })?;
    let base = environment.get("GITHUB_API_URL").unwrap_or(GITHUB);
    let repository = Api::at(Forge::GitHub, base)
        .and_then(|api| api.token(Token::Job(token.clone())))
        .and_then(|api| api.identified("reef").repository(path))
        .map_err(|error| format!("the repository `{path}` at {base}: {error}"))?;
    Ok((repository, token))
}

/// The variable `name`, which the GitHub Action sets.
fn needed<'e>(environment: &'e Environment, name: &str) -> Result<&'e str, String> {
    environment.get(name).ok_or_else(|| {
        format!(
            "{name} is not set; a branch or a pull request is made in the GitHub Action, which \
             sets it"
        )
    })
}

impl Upstream {
    /// The repository, the commit and the token the Action's `environment`
    /// and `secrets` give.
    ///
    /// # Errors
    ///
    /// What is not set, or not a repository on a forge.
    pub(crate) async fn of(
        environment: &Environment,
        secrets: &impl Secrets,
    ) -> Result<Self, String> {
        let (repository, token) = repository(environment, secrets).await?;
        let sha = needed(environment, "GITHUB_SHA")?.to_owned();
        Ok(Self {
            repository,
            token,
            sha,
            on: environment.get("GITHUB_REF_NAME").map(str::to_owned),
        })
    }

    /// The token, which no engine may be sent.
    pub(crate) fn token(&self) -> Secret<String> {
        self.token.clone()
    }

    /// The branch a run makes where it is not named: one for each commit
    /// translated.
    pub(crate) fn branch(&self) -> String {
        let short = self.sha.get(..12).unwrap_or(&self.sha);
        format!("reef/translate-{short}")
    }

    /// The text of a pull request of `translated`, which the forge is sent
    /// and so passes `redactor`.
    pub(crate) fn text(translated: &Translated, redactor: &Redactor, said: &Said) -> String {
        redactor.text(&said.markdown(translated)).into_owned()
    }

    /// Commits `files` to `branch` through `http`: to the one that is there,
    /// as `earlier` says it stands, or to one made at the checked-out commit.
    /// Where there is a text for one, `pull`, the pull request of it into
    /// `base`, or the branch the Action is on, is given it, and opened where
    /// there is none.
    pub(crate) async fn deliver<H: Http>(
        &self,
        http: &H,
        files: &[Written],
        (branch, earlier): (&str, &Earlier),
        base: Option<&str>,
        pull: Option<String>,
    ) -> Delivered {
        if files.is_empty() {
            return Delivered::Nothing;
        }
        let delivering = self.committed(http, files, (branch, earlier), base, pull);
        match delivering.await {
            Ok(delivered) => delivered,
            Err(why) => Delivered::Undelivered(why),
        }
    }

    async fn committed<H: Http>(
        &self,
        http: &H,
        files: &[Written],
        (branch, earlier): (&str, &Earlier),
        base: Option<&str>,
        pull: Option<String>,
    ) -> Result<Delivered, String> {
        let repository = &self.repository;
        if !earlier.there {
            let made = repository.create_branch(branch, &self.sha);
            let made = made.map_err(|error| format!("the branch `{branch}`: {error}"))?;
            run(made, http)
                .await
                .map_err(|error| format!("the branch `{branch}` cannot be made: {error}"))?;
        }
        let message = "Translate with Reef";
        for chunk in files.chunks(MOST_CHANGED) {
            let mut change = Change::new(message);
            for file in chunk {
                change = self.changed(http, change, branch, file).await?;
            }
            let committing = repository.commit_files(branch, &change);
            let committing = committing.map_err(|error| error.to_string())?;
            run(committing, http)
                .await
                .map_err(|error| format!("the commit to `{branch}`: {error}"))?;
        }
        let Some(body) = pull else {
            return Ok(Delivered::Branch {
                branch: branch.to_owned(),
                pull: earlier.pull.as_ref().map(|(_, url)| url.clone()),
            });
        };
        let body = format!("{body}\n\n{MARKER}");
        if let Some((number, url)) = &earlier.pull {
            let said = |error| format!("the pull request {url} cannot be given its text: {error}");
            let edit = PullEdit::new().body(&body);
            let editing = repository.edit_pull(*number, &edit).map_err(said)?;
            run(editing, http).await.map_err(said)?;
            return Ok(Delivered::Branch {
                branch: branch.to_owned(),
                pull: Some(url.clone()),
            });
        }
        let into = base.or(self.on.as_deref()).ok_or_else(|| {
            "no branch to merge into: GITHUB_REF_NAME is not set; name one with `--base`".to_owned()
        })?;
        let asked = NewPull::new("Translations from Reef", branch, into).body(&body);
        let opening = repository
            .open_pull(&asked)
            .map_err(|error| error.to_string())?;
        let opened = run(opening, http)
            .await
            .map_err(|error| format!("the pull request of `{branch}` into `{into}`: {error}"))?;
        Ok(Delivered::Branch {
            branch: branch.to_owned(),
            pull: Some(opened.url().to_owned()),
        })
    }

    /// `change`, which also writes `file` on `branch`: made where it was
    /// not there, and replaced where the branch holds what the run read.
    async fn changed<H: Http>(
        &self,
        http: &H,
        change: Change,
        branch: &str,
        file: &Written,
    ) -> Result<Change, String> {
        let path = &file.path;
        let Some(before) = &file.before else {
            return Ok(change.create(path, file.after.clone()));
        };
        let reading = self.repository.file(branch, path);
        let reading = reading.map_err(|error| format!("{path}: {error}"))?;
        let found = run(reading, http)
            .await
            .map_err(|error| format!("{path} cannot be read on `{branch}`: {error}"))?;
        match found {
            Some(found) if found.content() == before.as_slice() => {
                Ok(change.update(path, file.after.clone(), found.revision().clone()))
            }
            _ => Err(format!(
                "{path} on `{branch}` is not what the run read, and is left as it is; \
                 commit what the checkout changed first, or run again"
            )),
        }
    }
}

#[cfg(test)]
mod tests;
