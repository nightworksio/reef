//! Why an engine has no proposal.

use std::fmt;

/// Why an engine has no proposal for a message. In a chain, the next engine
/// is asked instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// Nothing answered: the egress policy refused the request, or the
    /// network failed. Why, without credentials.
    Unanswered(String),
    /// The service answered with a status that is no success, and what it
    /// said, with any credential in it withheld.
    Status {
        /// The status code.
        status: u16,
        /// The start of what it said.
        said: String,
    },
    /// The service answered, and not with what was asked for.
    Malformed(String),
    /// The model declined to translate, and why, as it said.
    Refused(String),
    /// The answer was cut off at the most tokens it may have.
    Truncated,
    /// The message and what may not be dropped of its context are more than
    /// one request of this engine may carry.
    OverBudget {
        /// What it costs.
        size: u32,
        /// What a request may cost.
        most: u32,
    },
    /// Something in the message was redacted, so it is not sent at all: a
    /// translation of what is left would lack it.
    Withheld,
    /// The message has something the form it is sent in cannot hold, so it is
    /// not sent: what was left out would be missing from the translation.
    Unsendable(String),
    /// The engine has no key, or another setting it needs.
    Unready(String),
    /// A person was asked, through the editor's queue. There is no proposal
    /// yet.
    Queued,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unanswered(why) => write!(f, "nothing answered: {why}"),
            Self::Status { status, said } => write!(f, "the service answered {status}: {said}"),
            Self::Malformed(what) => write!(f, "the answer cannot be read: {what}"),
            Self::Refused(why) => write!(f, "the model declined: {why}"),
            Self::Truncated => f.write_str("the answer was cut off at its most tokens"),
            Self::OverBudget { size, most } => write!(
                f,
                "the message alone costs {size}, more than the {most} a request may"
            ),
            Self::Withheld => f.write_str("the message had something redacted, so it was not sent"),
            Self::Unsendable(what) => write!(f, "the message cannot be sent: {what}"),
            Self::Unready(what) => write!(f, "the engine cannot be asked: {what}"),
            Self::Queued => f.write_str("a person was asked"),
        }
    }
}

impl std::error::Error for EngineError {}
