//! A forge's push: checked before its handler runs, and the run it asks for
//! sent to a queue, so that no request runs it.
//!
//! What the run does, a check run on the commit and the translation of what
//! it changed, is its consumer's, which comes with `reef serve` (R5.4): the
//! forge port opens no check run yet.

use std::sync::Arc;

use http::{HeaderMap, StatusCode};
use lunarlight_json::{New, Node, Step};
use lunarlight_moth::{Body, Json};
use lunarlight_problem::Problem;
use lunarlight_queue::{Message, MessageId, Unfit};
use lunarlight_webhook::Verified;
use serde::{Deserialize, Serialize};

use crate::Server;
use crate::problem;

/// A push to translate: the commit a branch of a repository moved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pushed {
    /// The repository, as `owner/name`.
    pub repository: String,
    /// The reference pushed, as `refs/heads/main`.
    pub reference: String,
    /// The commit it moved to.
    pub commit: String,
}

impl Pushed {
    /// The type of the event a queue carries one as.
    pub const EVENT: &'static str = "com.github.nightworksio.reef.pushed";
}

impl Message for Pushed {
    fn json<R>(&self, write: impl FnOnce(&New<'_>) -> R) -> R {
        write(&New::Object(vec![
            ("repository", New::String(&self.repository)),
            ("reference", New::String(&self.reference)),
            ("commit", New::String(&self.commit)),
        ]))
    }

    fn read(node: Node<'_>) -> Result<Self, Unfit> {
        let text = |key: &str| {
            let value = node.get(Step::Key(key)).and_then(|value| value.as_str());
            value
                .map(str::to_owned)
                .ok_or_else(|| Unfit::new(format!("it has no {key}")))
        };
        Ok(Self {
            repository: text("repository")?,
            reference: text("reference")?,
            commit: text("commit")?,
        })
    }
}

/// What GitHub sends of a push, as far as the run reads it.
#[derive(Deserialize)]
struct Push {
    #[serde(rename = "ref")]
    reference: String,
    after: String,
    repository: Repository,
}

/// The repository of a push.
#[derive(Deserialize)]
struct Repository {
    full_name: String,
}

/// What came of a delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Delivered {
    /// The run of a push was queued, under the delivery's id.
    Queued(String),
    /// The delivery was of an event Reef does not run on, as GitHub's
    /// `ping` when the hook is made.
    Ignored(String),
}

/// GitHub's delivery, as the hook verified it: a push queues its run, under
/// the delivery's id so that a delivery sent twice is run once, and any
/// other event is answered and left.
///
/// # Errors
///
/// A push that does not read as one, or the queue did not take it.
pub async fn github(
    server: Arc<Server>,
    verified: Verified,
    headers: HeaderMap,
    Body(body): Body,
) -> Result<(StatusCode, Json<Delivered>), Problem> {
    let event = headers.get("x-github-event");
    let event = event
        .and_then(|event| event.to_str().ok())
        .unwrap_or_default();
    if event != "push" {
        let ignored = Delivered::Ignored(event.to_owned());
        return Ok((StatusCode::OK, Json(ignored)));
    }
    let push: Push = serde_json::from_slice(&body).map_err(problem::unpushed)?;
    let id = verified.id().unwrap_or(push.after.as_str());
    let id = MessageId::new(id).map_err(problem::unpushed)?;
    let pushed = Pushed {
        repository: push.repository.full_name,
        reference: push.reference,
        commit: push.after,
    };
    let sent = server
        .pushes
        .send(server.sender.as_ref(), id.clone(), &pushed);
    sent.await.map_err(|_| problem::unqueued())?;
    let queued = Delivered::Queued(id.as_str().to_owned());
    Ok((StatusCode::ACCEPTED, Json(queued)))
}

#[cfg(test)]
mod tests;
