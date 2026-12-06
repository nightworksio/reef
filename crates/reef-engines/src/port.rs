//! The port every engine is behind.

use std::future::Future;

use reef_context::Payload;

use crate::error::EngineError;
use crate::proposal::{Attempt, Proposal};

/// What kind of engine it is, which decides what a chain asks of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A language model. It reads the whole payload, answers in a structured
    /// form, reviews a draft and is asked again with what was wrong.
    Llm,
    /// A translation API. It takes the texts and the few parameters it has,
    /// and is asked once.
    Mt,
    /// People, through the editor's queue. Nothing is sent anywhere.
    Human,
}

/// One message an engine is asked for.
///
/// It holds nothing but what `reef-context` assembled, every text of which
/// passed the redactor, and an earlier attempt, which an engine wrote. So
/// nothing unredacted can reach an engine.
#[derive(Debug, Clone, Copy)]
pub struct Ask<'a> {
    /// The message and its context.
    pub payload: &'a Payload,
    /// An earlier proposal to review or repair: the one the engine before it
    /// in the chain made, or its own, with what the checks found wrong.
    pub draft: Option<&'a Attempt>,
}

/// Something that proposes translations.
///
/// A plain trait whose method returns a `Send` future and names no runtime,
/// so one implementation serves the binary and a Worker alike.
pub trait Engine: Sync {
    /// Its id in `reef.toml`.
    fn id(&self) -> &str;

    /// What kind it is.
    fn kind(&self) -> Kind;

    /// What makes its answers differ from those of the same engine set up
    /// otherwise: the model, the API's version, the settings that change a
    /// translation. Part of the cache's key.
    fn version(&self) -> String;

    /// A proposal for each of `asks`, in their order.
    fn propose(
        &self,
        asks: &[Ask<'_>],
    ) -> impl Future<Output = Vec<Result<Proposal, EngineError>>> + Send;
}
