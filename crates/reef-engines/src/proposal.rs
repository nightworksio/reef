//! What an engine answers, before anything has checked it.

use serde::{Deserialize, Serialize};

use crate::validate::Problem;

/// One text of a translation, and when it is the one shown.
///
/// `when` is written as `reef-context` writes the conditions of a message's
/// texts: `one`, `ordinal:few`, `=0`, `2..*` or `device=mac`, with `&`
/// between several, and empty for a text that always applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// When it is shown.
    pub when: String,
    /// The text.
    pub text: String,
}

impl Said {
    /// `text`, shown `when`.
    #[must_use]
    pub fn new(when: &str, text: &str) -> Self {
        Self {
            when: when.to_owned(),
            text: text.to_owned(),
        }
    }
}

/// What an engine proposes for one message: plain texts and what it says of
/// them. Nothing has checked it yet: only
/// [`accept`](crate::accept) makes a [`Translation`](crate::Translation) of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    /// The id of the engine that proposed it.
    pub engine: String,
    /// A text for each variant.
    pub texts: Vec<Said>,
    /// How sure the engine is, from 0 to 100, where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<u8>,
    /// What it says a reviewer should know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What it cost, in tokens, as the service counted them or as they are
    /// estimated. Not kept in a cache: an answer from there costs nothing.
    #[serde(skip)]
    pub spent: u64,
}

/// An earlier proposal, with what is wrong with it: what an engine reviews
/// or repairs. Only a chain makes one, from what an engine answered, so an
/// engine is never handed a text that did not come from an engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    proposal: Proposal,
    problems: Vec<Problem>,
}

impl Attempt {
    pub(crate) fn new(proposal: Proposal, problems: Vec<Problem>) -> Self {
        Self { proposal, problems }
    }

    /// What was proposed.
    #[must_use]
    pub fn proposal(&self) -> &Proposal {
        &self.proposal
    }

    /// What the checks found wrong with it, the warnings among them.
    #[must_use]
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// Whether nothing that fails the gate was found.
    #[must_use]
    pub fn passes(&self) -> bool {
        self.problems.iter().all(|problem| !problem.blocks())
    }

    pub(crate) fn into_parts(self) -> (Proposal, Vec<Problem>) {
        (self.proposal, self.problems)
    }
}
