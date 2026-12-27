//! The messages of a queue somebody selected, to approve or mark outdated at
//! once.
//!
//! Each is selected at the version it was listed at then, which is what an
//! approval names: one that changed since is refused, however the list was
//! read again in between. What was refused stays selected, at what it is once
//! the list is read again, with why beside it.

use std::collections::BTreeMap;

use crate::api::{Done, Each, Listed, Outcome, Queue, Seen};

/// A message, by the path of its catalog and its key.
type Spot = (String, String);

/// One that is selected.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pick {
    /// The version it was seen at.
    seen: String,
    /// Why nothing came of it, where something was tried.
    why: Option<String>,
}

/// The messages selected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picked(BTreeMap<Spot, Pick>);

/// How many messages something was done with, and how many not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sum {
    /// Those it was done with.
    pub done: usize,
    /// Those it was not, which stay selected.
    pub left: usize,
}

fn spot(listed: &Listed) -> Spot {
    (listed.path.clone(), listed.key.clone())
}

/// Why nothing came of `each`, or none where it is done.
fn why(each: &Each) -> Option<String> {
    match &each.outcome {
        Outcome::Written { .. } => None,
        Outcome::Failed { problems } => {
            let blocking = problems.iter().filter(|found| found.blocks());
            let said: Vec<&str> = blocking.map(|found| found.what.as_str()).collect();
            Some(format!("The checks: {}.", said.join(", ")))
        }
        Outcome::Refused { what, todo, .. } => Some(format!("Refused: {what}; {todo}.")),
    }
}

impl Picked {
    /// Whether `listed` is selected.
    #[must_use]
    pub fn has(&self, listed: &Listed) -> bool {
        self.0.contains_key(&spot(listed))
    }

    /// Why nothing came of `listed`, where something was tried.
    #[must_use]
    pub fn why(&self, listed: &Listed) -> Option<&str> {
        self.0.get(&spot(listed))?.why.as_deref()
    }

    /// `listed` selected as it is listed.
    pub fn add(&mut self, listed: &Listed) {
        let pick = Pick {
            seen: listed.version.clone(),
            why: None,
        };
        self.0.entry(spot(listed)).or_insert(pick);
    }

    /// `listed` selected, or no more where it was.
    pub fn turn(&mut self, listed: &Listed) {
        if self.0.remove(&spot(listed)).is_none() {
            self.add(listed);
        }
    }

    /// How many are selected.
    #[must_use]
    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// How many of them are none of `shown`: approved with the others, so
    /// said beside them.
    #[must_use]
    pub fn unseen(&self, shown: &[Listed]) -> usize {
        let shown = shown.iter().filter(|listed| self.has(listed)).count();
        self.count().saturating_sub(shown)
    }

    /// Each as a request names it.
    #[must_use]
    pub fn messages(&self) -> Vec<Seen> {
        let picks = self.0.iter().map(|((path, key), pick)| Seen {
            path: path.clone(),
            key: key.clone(),
            seen: pick.seen.clone(),
        });
        picks.collect()
    }

    /// What came of those `done` names: what was done is selected no more, and
    /// what was not stays, with why.
    pub fn came(&mut self, done: &Done) -> Sum {
        let mut sum = Sum { done: 0, left: 0 };
        for each in &done.outcomes {
            let at = (each.path.clone(), each.key.clone());
            let why = why(each);
            if why.is_none() {
                self.0.remove(&at);
                sum.done = sum.done.saturating_add(1);
            } else {
                sum.left = sum.left.saturating_add(1);
                if let Some(pick) = self.0.get_mut(&at) {
                    pick.why = why;
                }
            }
        }
        sum
    }

    /// Those that were refused, seen as `queue` lists them now that it was
    /// read again; one it has no more is selected no more. Any other stays as
    /// it was seen.
    pub fn read(&mut self, queue: &Queue) {
        self.0.retain(|(path, key), pick| {
            let mut messages = queue.messages.iter();
            let now = messages.find(|listed| listed.path == *path && listed.key == *key);
            if let Some(now) = now.filter(|_| pick.why.is_some()) {
                pick.seen.clone_from(&now.version);
            }
            now.is_some()
        });
    }
}

#[cfg(test)]
mod tests;
