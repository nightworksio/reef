//! What the handlers read: the project's settings and the ports a host
//! hands over.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use lunarlight_clock::Clock;
use lunarlight_files::DynFiles;
use lunarlight_lock::{Guard, Lock};
use lunarlight_moth::Holds;
use lunarlight_queue::{DynSender, Queue};
use lunarlight_rand::Random;
use lunarlight_redact::Redactor;
use lunarlight_signin::Csrf;
use lunarlight_store::DynKv;
use reef_config::Config;
use reef_context::Code;
use reef_engines::{DynEngine, InMemory, Spent};
use reef_model::{Locale, Role};
use reef_store::{Notes, Space};
use reef_workflow::Person;

use crate::assist::Retranslate;
use crate::checkout::DynCheckout;
use crate::hook::Pushed;
use crate::names::Names;

/// The store a host hands over: where comments and history are kept, and, in
/// `store` and `hybrid` truth, the messages and where they stand.
pub type Store = Arc<dyn DynKv + Send>;

/// What every handler of the API reads.
pub struct Server {
    /// The project's settings.
    pub config: Config,
    /// Its files, where its catalogs and records are, read one at a time.
    pub files: Arc<dyn DynFiles + Send>,
    /// The same files as a whole: which there are, and what an edit made of
    /// them written.
    pub checkout: Arc<dyn DynCheckout + Send>,
    /// Now.
    pub clock: Arc<dyn Clock + Send>,
    /// The origins a state-changing request is taken from.
    pub csrf: Csrf,
    /// The queue each push's run is sent to.
    pub pushes: Queue<Pushed>,
    /// The queue each translation again is sent to, which the application
    /// consumes.
    pub retranslations: Queue<Retranslate>,
    /// What sends to them.
    pub sender: Arc<dyn DynSender + Send>,
    /// Where a job's id and its consumer's waits are drawn from.
    pub random: Arc<dyn Random + Send>,
    /// The engines the host built, by their ids: each reached through the
    /// egress the host built it with.
    pub engines: BTreeMap<String, Box<dyn DynEngine + Send>>,
    /// What everything sent to an engine passes first: the rules that ship,
    /// and every key the host holds.
    pub redactor: Redactor,
    /// The tokens the engines were asked for, by every request and job:
    /// `[context.budget]` holds them together, over what its `per` says
    /// ([`tally::spent`](crate::tally::spent)).
    pub spent: Arc<Spent>,
    /// The engines' answers, kept since the server started, so that a
    /// message asked again is not paid for again.
    pub cache: InMemory,
    /// Where the code uses each key, where the host scanned it: none where
    /// it has no code to scan, as a Worker has none.
    pub code: Option<Arc<dyn Code + Send + Sync>>,
    /// The store, where the layer has one, and where the project's records are
    /// in it: what people said of each message and what was done to it, and,
    /// in `store` and `hybrid` truth, the messages and where they stand.
    pub store: Option<(Store, Space)>,
    /// What people are called, where somebody signs in: nobody but one uses
    /// `reef edit`.
    pub names: Option<Names>,
    /// Held from an edit's read of the files to its write, so that two
    /// edits at once are made one after the other.
    pub writing: Writing,
}

/// How the edits of one process wait for one another: one at a time, unless it
/// is [`apart`](Self::apart), as `reef edit` and `reef serve` serve one
/// checkout. Where the truth is the store, its compare-and-set keeps the edits
/// of two processes apart.
///
/// Lunarlight's lock: fair, safe to cancel, and with no runtime. It is made here
/// alone, and taken wherever files are written: an edit, a job and a conflict
/// settled, and by whatever else of the process writes them
/// ([`shared`](Self::shared)).
#[derive(Debug)]
pub struct Writing(Option<Arc<Lock<()>>>);

/// One edit at a time.
impl Default for Writing {
    fn default() -> Self {
        Self(Some(Arc::new(Lock::new(()))))
    }
}

impl Writing {
    /// No edit waits for another: for a host whose [`Checkout`] and store each
    /// refuse a write of what changed since it was read, whoever changed it, as
    /// a branch does and a directory of the disk does not.
    ///
    /// A Worker needs it. It serves a project from many isolates, so that a
    /// lock in one keeps no two edits apart, and a request that waits in it is
    /// woken by another, whose own end would end them both.
    ///
    /// [`Checkout`]: crate::Checkout
    #[must_use]
    pub const fn apart() -> Self {
        Self(None)
    }

    /// The lock itself, for what else of the process writes the same files:
    /// none where no edit waits for another.
    #[must_use]
    pub fn shared(&self) -> Option<Arc<Lock<()>>> {
        self.0.clone()
    }

    /// Held until what is written is, where edits wait for one another.
    pub(crate) async fn turn(&self) -> Option<Guard<'_, ()>> {
        match &self.0 {
            Some(one) => Some(one.lock().await),
            None => None,
        }
    }
}

impl Server {
    /// What people said of each message and what was done to it, where there
    /// is a store to keep it in.
    pub(crate) fn notes(&self) -> Option<Notes<Store>> {
        let (kv, space) = self.store.as_ref()?;
        Some(Notes::new(Arc::clone(kv), space.clone()))
    }

    /// Whether `person` holds a role in `locale` that includes `role`, by
    /// the language's workflow: what every route that asks for a role asks.
    pub(crate) fn holds(&self, person: &Person, locale: &Locale, role: &str) -> bool {
        let workflow = self.config.workflow.get(locale);
        let role = Role::new(role);
        let held = person.roles.of(locale);
        held.iter().any(|held| workflow.holds(held, &role))
    }

    /// Whether some move into the last state of `locale`'s workflow is
    /// `person`'s to make, by the role it needs of them.
    pub(crate) fn approves(&self, person: &Person, locale: &Locale) -> bool {
        let workflow = self.config.workflow.get(locale);
        let last = workflow.states.last();
        let mut ways = workflow.transitions.iter();
        ways.any(|way| {
            let theirs = |role: Role| self.holds(person, locale, role.as_str());
            Some(&way.to) == last && workflow.needs(way).is_none_or(theirs)
        })
    }
}

impl fmt::Debug for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Server")
            .field("pushes", &self.pushes)
            .finish_non_exhaustive()
    }
}

impl Holds<Csrf> for Server {
    fn part(&self) -> Csrf {
        self.csrf.clone()
    }
}

#[cfg(test)]
mod tests {
    use lunarlight_testkit::answered;

    use super::Writing;

    #[test]
    fn an_edit_waits_for_the_one_before_it_unless_they_are_kept_apart_elsewhere() {
        let one = Writing::default();
        let held = answered(one.turn()).unwrap();
        assert!(held.is_some());
        assert!(answered(one.turn()).is_err());
        drop(held);
        assert!(answered(one.turn()).unwrap().is_some());
        let apart = Writing::apart();
        assert!(answered(apart.turn()).unwrap().is_none());
        assert!(apart.shared().is_none());
    }

    #[test]
    fn what_else_writes_the_files_and_an_edit_wait_for_one_another() {
        let writing = Writing::default();
        let shared = writing.shared().unwrap();
        let theirs = answered(shared.lock()).unwrap();
        assert!(answered(writing.turn()).is_err());
        drop(theirs);
        let edit = answered(writing.turn()).unwrap();
        assert!(edit.is_some() && shared.try_lock().is_none());
        drop(edit);
        assert!(shared.try_lock().is_some());
    }
}
