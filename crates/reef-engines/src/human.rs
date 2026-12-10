//! People, through the editor's queue.

use std::future::Future;
use std::sync::{Mutex, MutexGuard, PoisonError};

use reef_context::Payload;

use crate::error::EngineError;
use crate::port::{Ask, Engine, Kind, Proposed};
use crate::proposal::Attempt;
use crate::wire::awaited;

/// The engine that asks people: it sends nothing anywhere, and records what
/// it was asked for the editor to show (R5).
#[derive(Debug, Default)]
pub struct Human {
    wanted: Mutex<Vec<Wanted>>,
}

/// A message a person is asked to translate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// The message and what is known of it, as an engine would have been
    /// told.
    pub payload: Payload,
    /// What an engine proposed before, with what the checks found wrong
    /// with it, for the person to start from.
    pub draft: Option<Attempt>,
}

impl Human {
    /// What people were asked for so far, in order.
    #[must_use]
    pub fn wanted(&self) -> Vec<Wanted> {
        self.held().clone()
    }

    /// What people were asked for, which is then no longer held here: for
    /// the store that keeps the queue.
    #[must_use]
    pub fn take(&self) -> Vec<Wanted> {
        std::mem::take(&mut *self.held())
    }

    /// Puts `ask` in the queue.
    pub(crate) fn record(&self, ask: &Ask<'_>) {
        self.held().push(Wanted {
            payload: ask.payload.clone(),
            draft: ask.draft.cloned(),
        });
    }

    fn held(&self) -> MutexGuard<'_, Vec<Wanted>> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Engine for Human {
    fn id(&self) -> &'static str {
        "human"
    }

    fn kind(&self) -> Kind {
        Kind::Human
    }

    fn version(&self) -> String {
        "human".to_owned()
    }

    /// Records each ask, and answers that a person was asked.
    fn propose(&self, asks: &[Ask<'_>]) -> impl Future<Output = Proposed> + Send {
        awaited(move || {
            for ask in asks {
                self.record(ask);
            }
            Proposed {
                answers: vec![Err(EngineError::Queued); asks.len()],
                spent: 0,
            }
        })
    }
}
