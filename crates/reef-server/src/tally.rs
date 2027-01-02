//! What the engines were asked for in a day or a month, counted in the store.
//!
//! `[context.budget] per` says over what its tokens are counted. A day's and a
//! month's are of every process that serves the project, and outlive each: a
//! Worker runs in many isolates, and what one of them counts is no count.

use std::sync::Arc;

use lunarlight_clock::Clock;
use lunarlight_store::{Change, Record, RecordError, Records, Unfit};
use reef_config::{Config, Per};
use reef_engines::{Reserved, Spent, Tally, Uncounted, affordable};
use reef_store::{Kind, Space};
use serde::{Deserialize, Serialize};

use crate::Store;

/// What the engines of the project `config` configures are counted in: `store`
/// where it has a budget of a day or a month, and the memory of this process
/// where that is of a run, there is none, or there is no store.
#[must_use]
pub fn spent(
    config: &Config,
    store: Option<&(Store, Space)>,
    clock: &Arc<dyn Clock + Send>,
) -> Spent {
    let days = config.budget.and_then(|budget| dated(budget.per));
    match (days, store) {
        (Some(dated), Some((store, space))) => Spent::kept(Stored {
            records: Records::new(Arc::clone(store)),
            at: space.all(Kind::Spent),
            clock: Arc::clone(clock),
            dated,
        }),
        _ => Spent::default(),
    }
}

/// How much of a time, `2027-01-02T10:00:00Z`, says what is counted together.
const fn dated(per: Per) -> Option<usize> {
    match per {
        Per::Run => None,
        Per::Day => Some("2027-01-02".len()),
        Per::Month => Some("2027-01".len()),
    }
}

/// The count of a day or a month, each a record of its own.
struct Stored {
    records: Records<Store>,
    at: Vec<String>,
    clock: Arc<dyn Clock + Send>,
    dated: usize,
}

/// A count, as the store keeps it.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Counted {
    tokens: u64,
}

impl Record for Counted {
    fn to_bytes(&self) -> Result<Vec<u8>, Unfit> {
        serde_json::to_vec(self).map_err(Unfit::new)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Unfit> {
        serde_json::from_slice(bytes).map_err(Unfit::new)
    }
}

impl Stored {
    /// The day or the month it is, which is one of UTC, wherever the server is.
    fn now(&self) -> String {
        let now = self.clock.now().to_string();
        now.chars().take(self.dated).collect()
    }

    /// Where what is spent `over` a day or a month is counted.
    fn over(&self, over: &str) -> Vec<String> {
        let mut at = self.at.clone();
        at.push(over.to_owned());
        at
    }
}

/// What the store said of its failure is not repeated: it may quote a key.
fn uncounted(_: RecordError) -> Uncounted {
    Uncounted
}

impl Tally for Stored {
    async fn total(&self) -> Result<u64, Uncounted> {
        let held: Option<Counted> = self
            .records
            .get(&self.over(&self.now()))
            .await
            .map_err(uncounted)?;
        Ok(held.unwrap_or_default().tokens)
    }

    async fn reserve(&self, costs: &[u64], most: u64) -> Result<Reserved, Uncounted> {
        let over = self.now();
        let mut taken = Vec::new();
        let step = |held: Option<Counted>| {
            let tokens = held.unwrap_or_default().tokens;
            let (may, total) = affordable(costs, tokens, most);
            taken = may;
            if total == tokens {
                Change::Leave
            } else {
                Change::Keep(Counted { tokens: total })
            }
        };
        let made = self.records.update(&self.over(&over), step).await;
        made.map_err(uncounted)?;
        Ok(Reserved { may: taken, over })
    }

    async fn settle(&self, over: &str, reserved: u64, spent: u64) -> Result<(), Uncounted> {
        if reserved == spent {
            return Ok(());
        }
        let step = |held: Option<Counted>| {
            let tokens = held.unwrap_or_default().tokens;
            let tokens = tokens.saturating_sub(reserved).saturating_add(spent);
            Change::Keep(Counted { tokens })
        };
        let made = self.records.update(&self.over(over), step).await;
        made.map(|_| ()).map_err(uncounted)
    }
}

#[cfg(test)]
mod tests;
