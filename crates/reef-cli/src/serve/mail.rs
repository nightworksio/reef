//! The mail of a sign-in link, sent as the environment says: over SMTP, or
//! through a provider's API.

use lunarlight_clock::SystemClock;
use lunarlight_egress::{Outward, Policy};
use lunarlight_mailer::Ways;
use lunarlight_moth_tokio::TokioTimer;
use lunarlight_rand::SystemRandom;
use lunarlight_secret::Secrets;
use lunarlight_settings::{Fault, Reader};
use lunarlight_signin::{Outbox, WhyLost};
use lunarlight_signin_mailer::Notifier;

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
    let mailer = ways.mailer(from, SystemClock, SystemRandom).await?;
    // An error names its kind and the server's codes, and never an address
    // or a link.
    let notifier = Notifier::lettering(mailer).telling(|kind, error| {
        log(&format!("the mail `{kind}` was not sent: {error}"));
    });
    Ok(Outbox::new(notifier, |lost| {
        // Why a mail failed is said above.
        if lost.why() != WhyLost::Unsent {
            log(&lost.to_string());
        }
    }))
}

#[cfg(test)]
mod tests;
