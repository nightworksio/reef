//! What carries the mail of a sign-in link, set up as a host's settings say.

use std::sync::Arc;

use lunarlight_clock::SystemClock;
use lunarlight_mailer::Ways;
use lunarlight_rand::SystemRandom;
use lunarlight_secret::Secrets;
use lunarlight_settings::{Fault, Reader};
use lunarlight_signin::{Notice, Notices, Outbox, Unsent, WhyLost};
use lunarlight_signin_mailer::Notifier;

use crate::Log;

/// Where the mail of a sign-in link waits until its request was answered, over
/// the one of `ways` the settings of `from` name. `log` is told of one that was
/// not sent, and never to whom.
///
/// # Errors
///
/// The first setting that is missing or wrong. `from` keeps every one.
pub async fn outbox<S: Secrets + ?Sized>(
    ways: Ways,
    from: &mut Reader<'_, S>,
    log: Log,
) -> Result<Outbox, Fault> {
    let mailer = ways.mailer(from, SystemClock, SystemRandom).await?;
    let unsent = Arc::clone(&log);
    // An error names its kind and the server's codes, and never an address
    // or a link.
    let notifier = Notifier::lettering(mailer).telling(move |kind, error| {
        unsent(&format!("the mail `{kind}` was not sent: {error}"));
    });
    Ok(Outbox::new(notifier, move |lost| {
        // Why a mail failed is said above.
        if lost.why() != WhyLost::Unsent {
            log(&lost.to_string());
        }
    }))
}

/// The outbox of a project that mails nobody.
#[must_use]
pub fn unmailed() -> Outbox {
    Outbox::new(Unasked, |_| ())
}

/// The sender of a project that mails nobody.
struct Unasked;

impl Notices for Unasked {
    fn send(&self, _: Notice) -> impl Future<Output = Result<(), Unsent>> + Send {
        std::future::ready(Err(Unsent))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use lunarlight_secret::EnvSecrets;
    use lunarlight_testkit::{ScriptedHttp, answered};

    use super::*;

    fn taken() -> Notice {
        Notice::Taken {
            to: "ada@example.test".into(),
        }
    }

    /// The outbox the variables `of` set up, or why there is none, and what is
    /// said of it.
    fn made(of: &[(&str, &str)]) -> (Result<Outbox, String>, Arc<Mutex<Vec<String>>>) {
        let owned = of.iter();
        let owned = owned.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        let secrets = EnvSecrets::from_vars(owned);
        let mut from = Reader::new(&secrets);
        let said = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&said);
        let log = move |what: &str| log.lock().unwrap().push(what.to_owned());
        // The mails here hold no link to send, so the service is asked nothing.
        let service = Arc::new(ScriptedHttp::default());
        let ways = Ways::api(Arc::clone(&service));
        let outbox = answered(outbox(ways, &mut from, Arc::new(log))).unwrap();
        service.finish().unwrap();
        let outbox = from.finish(|| outbox).map_err(|error| error.to_string());
        (outbox, said)
    }

    #[test]
    fn a_mail_that_is_lost_is_said_without_whom_it_was_for() {
        let (outbox, said) = made(&[
            ("MAIL_THROUGH", "postmark"),
            ("MAIL_FROM", "reef@example.test"),
            ("POSTMARK_TOKEN", "k"),
        ]);
        let outbox = outbox.unwrap();
        // The notifier words a sign-in link alone, and says it sent no other.
        outbox.put(taken());
        answered(outbox.finish().unwrap()).unwrap();
        let first = std::mem::take(&mut *said.lock().unwrap());
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(first[0].starts_with("the mail `"), "{first:?}");
        assert!(first[0].contains("` was not sent: "), "{first:?}");
        // One that waits as the process ends is said on its way out.
        outbox.put(taken());
        drop(outbox);
        let last = said.lock().unwrap();
        assert_eq!(last.len(), 1, "{last:?}");
        assert!(!last[0].starts_with("the mail `"), "{last:?}");
        assert!(!format!("{first:?}{last:?}").contains("ada@"), "{last:?}");
    }

    #[test]
    fn a_setting_that_is_missing_is_named() {
        let (outbox, _) = made(&[("MAIL_THROUGH", "postmark"), ("POSTMARK_TOKEN", "k")]);
        assert_eq!(
            outbox.map(|_| ()).unwrap_err(),
            "1 setting cannot be used: MAIL_FROM is missing"
        );
    }

    #[test]
    fn a_project_that_mails_nobody_sends_nothing() {
        assert_eq!(answered(Unasked.send(taken())).unwrap(), Err(Unsent));
        assert!(unmailed().finish().is_none());
    }
}
