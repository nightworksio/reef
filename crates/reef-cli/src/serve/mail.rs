//! The mail of a sign-in link, sent as the environment says: over SMTP, or
//! through a provider's API.

use std::sync::Arc;

use lunarlight_clock::SystemClock;
use lunarlight_egress::{Outward, Policy};
use lunarlight_moth_auth::DynSender;
use lunarlight_moth_mail::{Api, Apis, Auth, Mailbox, Mailer, Opening, Smtp, Transport};
use lunarlight_moth_tokio::TokioTimer;
use lunarlight_rand::SystemRandom;
use lunarlight_secret::Secret;

use super::{log, required};
use crate::server::{Stopped, refused};
use crate::translate::Environment;

/// Whom the mail is from.
const FROM: &str = "REEF_MAIL_FROM";

/// The provider whose API sends it: `postmark` or `resend`.
const API: &str = "REEF_MAIL_API";

/// The provider's key.
const API_KEY: &str = "REEF_MAIL_KEY";

/// The mail server, where no provider is named.
const HOST: &str = "REEF_SMTP_HOST";

/// Its port, where it is not its opening's own.
const PORT: &str = "REEF_SMTP_PORT";

/// How a session with it is opened: `starttls`, `tls` or `plain`.
const TLS: &str = "REEF_SMTP_TLS";

/// Whom it signs in, where it asks.
const USER: &str = "REEF_SMTP_USER";

/// With what.
const PASSWORD: &str = "REEF_SMTP_PASSWORD";

/// What sends the mail `environment` describes.
pub(super) fn notifier(environment: &Environment) -> Result<Arc<dyn DynSender + Send>, Stopped> {
    let from = required(environment, FROM, "whom the mail of a sign-in link is from")?;
    let from = Mailbox::parse(from).map_err(|_| refused(format!("{FROM} is no address")))?;
    let Some(name) = environment.get(API) else {
        let server = smtp(environment, from.address().domain())?;
        return sending(from, server);
    };
    let key = required(
        environment,
        API_KEY,
        "the key of the provider REEF_MAIL_API names",
    )?;
    let key = Secret::named(API_KEY, key.to_owned());
    let api = match name {
        "postmark" => Api::postmark(key),
        "resend" => Api::resend(key),
        _ => return Err(refused(format!("{API} is `postmark` or `resend`"))),
    };
    let http = lunarlight_egress_reqwest::client(Policy::default()).map_err(refused)?;
    let api = api.map_err(refused)?;
    sending(from, Apis::new(vec![api], http).map_err(refused)?)
}

fn sending(
    from: Mailbox,
    transport: impl Transport + Send + 'static,
) -> Result<Arc<dyn DynSender + Send>, Stopped> {
    // The domain messages' ids are written at.
    let domain = from.address().domain().to_owned();
    let mailer = Mailer::new(from, &domain, transport, SystemClock, SystemRandom);
    // An error names its kind and the server's codes, and never an address
    // or a link.
    let notifier = mailer.map_err(refused)?.lettering();
    let notifier = notifier.telling(|kind, error| {
        log(&format!("the mail `{kind}` was not sent: {error}"));
    });
    Ok(Arc::new(notifier))
}

/// The mail server `environment` names.
fn smtp(
    environment: &Environment,
    domain: &str,
) -> Result<impl Transport + Send + 'static, Stopped> {
    let what = "the server that sends the mail of a sign-in link, or name a provider in \
                REEF_MAIL_API";
    let host = required(environment, HOST, what)?;
    let opening = match environment.get(TLS).unwrap_or("starttls") {
        "starttls" => Opening::StartTls,
        "tls" => Opening::Tls,
        "plain" => Opening::Plain,
        _ => return Err(refused(format!("{TLS} is `starttls`, `tls` or `plain`"))),
    };
    let mut server = Smtp::new(host, opening, domain).map_err(refused)?;
    if let Some(port) = environment.get(PORT) {
        let port = port
            .parse()
            .map_err(|_| refused(format!("{PORT} is no port")))?;
        server = server.port(port).map_err(refused)?;
    }
    if let Some(user) = environment.get(USER) {
        let password = required(environment, PASSWORD, "the password of REEF_SMTP_USER")?;
        let password = Secret::named(PASSWORD, password.to_owned());
        server = server.signing_in(Auth::plain(user, password).map_err(refused)?);
    }
    // Whoever runs the server names it, and a relay is often on the network
    // the server is on.
    let policy = Policy::default().outward(Outward::InternalAllowed);
    let dialer = lunarlight_egress_tokio::client(policy).map_err(refused)?;
    Ok(server.over(dialer, SystemClock, TokioTimer))
}

#[cfg(test)]
mod tests;
