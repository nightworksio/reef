//! What was spent on the engines, and where it is counted.

use std::error::Error;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// That a count could not be read or kept, so nobody knows what is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Uncounted;

impl fmt::Display for Uncounted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("what the engines spent could not be counted")
    }
}

impl Error for Uncounted {}

/// What a [`Tally`] reserved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reserved {
    /// Which of the costs asked for may be spent, in their order.
    pub may: Vec<bool>,
    /// What it was counted over, such as `2027-01`, which a day or a month may be
    /// past by the time it is settled.
    pub over: String,
}

lunarlight_port::port! {
    /// A count that several processes share, as one in a store is.
    pub trait Tally: Sync {
        /// The tokens counted so far.
        fn total(&self) -> impl Future<Output = Result<u64, Uncounted>> + Send => total_boxed;

        /// Which of `costs` are still within `most`, each of those counted from
        /// here on, in one step: of two that reserve at once, the second counts
        /// on what the first left. See [`affordable`].
        fn reserve(&self, costs: &[u64], most: u64) -> impl Future<Output = Result<Reserved, Uncounted>> + Send => reserve_boxed;

        /// What was `reserved` counted as what it came to, `spent`, where it was
        /// counted: `over` is what [`reserve`](Self::reserve) said.
        fn settle(&self, over: &str, reserved: u64, spent: u64) -> impl Future<Output = Result<(), Uncounted>> + Send => settle_boxed;
    }
    /// [`Tally`] as a trait object, which a host chooses as it runs.
    pub trait DynTally;
}

/// Which of `costs` are within `most` where `total` is counted already, each in
/// its turn, and the total with those.
#[must_use]
pub fn affordable(costs: &[u64], total: u64, most: u64) -> (Vec<bool>, u64) {
    let mut total = total;
    let may = costs.iter().map(|cost| {
        let with = total.saturating_add(*cost);
        let may = with <= most;
        if may {
            total = with;
        }
        may
    });
    (may.collect(), total)
}

/// The tokens spent, counted across the runs that share it: a server's
/// requests, which a budget holds together as it holds one run.
#[derive(Default)]
pub struct Spent {
    /// What was spent through this one.
    here: Mutex<u64>,
    /// Where a budget is counted instead, where more than this process spend it.
    kept: Option<Box<dyn DynTally + Send>>,
}

impl fmt::Debug for Spent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut spent = f.debug_struct("Spent");
        spent.field("here", &self.tokens()).finish_non_exhaustive()
    }
}

impl Spent {
    /// One whose budget is counted in `tally`.
    #[must_use]
    pub fn kept(tally: impl Tally + Send + 'static) -> Self {
        Self {
            here: Mutex::default(),
            kept: Some(Box::new(tally)),
        }
    }

    /// The tokens spent through this one so far.
    #[must_use]
    pub fn tokens(&self) -> u64 {
        *self.here()
    }

    /// Whether a budget of `most` tokens is spent, by whoever counts where this
    /// one does.
    ///
    /// # Errors
    ///
    /// That it is not known.
    pub async fn reached(&self, most: u64) -> Result<bool, Uncounted> {
        let total = match &self.kept {
            Some(kept) => kept.total_boxed().await?,
            None => self.tokens(),
        };
        Ok(total >= most)
    }

    fn here(&self) -> MutexGuard<'_, u64> {
        self.here.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Which of `costs` may be spent within `budget`, where there is one. They
    /// then are. Where that could not be counted none may: a budget that opens
    /// where its store is down is none.
    pub(crate) async fn afford(&self, costs: &[u64], budget: Option<u64>) -> Reserved {
        // Where every answer was kept there is nothing to count.
        let kept = self.kept.as_ref().filter(|_| !costs.is_empty());
        let (Some(kept), Some(most)) = (kept, budget) else {
            let mut here = self.here();
            let (may, total) = affordable(costs, *here, budget.unwrap_or(u64::MAX));
            *here = total;
            return Reserved {
                may,
                over: String::new(),
            };
        };
        let reserved = kept.reserve_boxed(costs, most).await;
        let reserved = reserved.unwrap_or_else(|_| Reserved {
            may: vec![false; costs.len()],
            over: String::new(),
        });
        let taken = costs.iter().zip(&reserved.may).filter(|(_, may)| **may);
        let taken: u64 = taken.map(|(cost, _)| *cost).sum();
        let mut here = self.here();
        *here = here.saturating_add(taken);
        reserved
    }

    /// Counts what was `reserved` as what it came to, `spent`, `over` what it was
    /// reserved in. Where a store does not take it, what was reserved stays
    /// counted there.
    pub(crate) async fn settle(
        &self,
        over: &str,
        (reserved, spent): (u64, u64),
        budget: Option<u64>,
    ) {
        {
            let mut here = self.here();
            *here = here.saturating_sub(reserved).saturating_add(spent);
        }
        if let (Some(kept), Some(_)) = (&self.kept, budget) {
            let _ = kept.settle_boxed(over, reserved, spent).await;
        }
    }
}
