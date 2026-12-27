//! Who asks, and `reef edit`'s guard of the one machine it serves.

use std::sync::Arc;

use http::request::Parts;
use lunarlight_http::Listening;
use lunarlight_moth::{Answered, App, Before, Extract, Incoming, Wiring};
use lunarlight_problem::Problem;
use lunarlight_signin::{Csrf, SignInRefusal};
use reef_workflow::Person;

use crate::problem;

/// Who sent a request, as the host's middleware put them beside it: a handler
/// that takes one refuses a request nothing admitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asker(pub Person);

impl<C> Extract<C> for Asker {
    type Refused = Problem;

    /// Nothing that an application is refused for the want of: whichever of a
    /// host's middleware puts them there is run for every request, and one of
    /// a host that has none is refused as nobody's.
    fn wiring() -> Wiring {
        Wiring::nothing()
    }

    fn extract(incoming: &Incoming, _: &Arc<C>) -> Result<Self, Problem> {
        let person = incoming.extensions().get::<Person>().cloned();
        person.map(Self).ok_or_else(problem::nobody)
    }
}

/// `reef edit`'s middleware: every request is the one person on this
/// machine, an admin of every language, as [`Person::local`] is.
///
/// It names nobody else, so it is taken only where [`local`] guards the
/// application: nothing but this machine reaches it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Local;

impl Before for Local {
    fn before(&self, request: &mut Parts) -> impl Future<Output = Result<(), Answered>> + Send {
        request.extensions.insert(Person::local());
        std::future::ready(Ok(()))
    }
}

/// `app` as `reef edit` serves it on this machine, at `port`: a request
/// whose `Host` or `Origin` names anything but the loopback port is
/// refused, so a page of a name that rebinds to this machine reaches
/// nothing, and every request is the one local person.
#[must_use]
pub fn local<C: Send + Sync + 'static>(app: App<C>, port: u16) -> App<C> {
    app.listening(Listening::here(port)).before(Local)
}

/// The origins of a page `reef edit` serves at `port`, the only ones a
/// state-changing request is taken from.
///
/// # Errors
///
/// None the loopback origins meet: [`Csrf::new`] refuses an origin that
/// does not read.
pub fn loopback(port: u16) -> Result<Csrf, SignInRefusal> {
    let origins = [
        format!("http://localhost:{port}"),
        format!("http://127.0.0.1:{port}"),
        format!("http://[::1]:{port}"),
    ];
    Csrf::new(origins.iter().map(String::as_str))
}

#[cfg(test)]
mod tests;
