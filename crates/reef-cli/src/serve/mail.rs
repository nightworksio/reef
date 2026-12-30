//! The mail of a sign-in link, sent as the environment says: over SMTP, or
//! through a provider's API.

use std::sync::Arc;

use lunarlight_clock::SystemClock;
use lunarlight_egress::{Outward, Policy};
use lunarlight_mailer::Ways;
use lunarlight_moth_tokio::TokioTimer;
use lunarlight_secret::Secrets;
use lunarlight_settings::{Fault, Reader};
use lunarlight_signin::Outbox;

use super::log;
use crate::server::{Stopped, refused};

/// What a mail may be sent through: a server or a provider's API.
pub(super) fn ways() -> Result<Ways, Stopped> {
    // Whoever runs the server names it, and a relay is often on the network
    // the server is on.
    let inside = Policy::default().outward(Outward::InternalAllowed);
    let dialer = lunarlight_egress_tokio::client(inside).map_err(refused)?;
    let http = lunarlight_egress_reqwest::client(Policy::default()).map_err(refused)?;
    Ok(Ways::smtp(dialer, SystemClock, TokioTimer).or_api(http))
}

/// Where the mail of a sign-in link waits until its request was answered, over
/// the one of `ways` the settings of `from` name.
pub(super) async fn outbox<S: Secrets + ?Sized>(
    ways: Ways,
    from: &mut Reader<'_, S>,
) -> Result<Outbox, Fault> {
    reef_auth::outbox(ways, from, Arc::new(log)).await
}

#[cfg(test)]
mod tests;
