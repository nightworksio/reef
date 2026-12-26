//! The port every engine is behind.

use reef_config::PerRequest;
use reef_context::{Payload, tokens};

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
/// passed the redactor, and an earlier attempt, whose
/// [`shown`](Attempt::shown) texts and [`told`](Attempt::told) problems passed
/// it too. An engine sends those, and never the attempt's own proposal.
#[derive(Debug, Clone, Copy)]
pub struct Ask<'a> {
    /// The message and its context.
    pub payload: &'a Payload,
    /// An earlier proposal to review or repair: the one the engine before it
    /// in the chain made, or its own, with what the checks found wrong.
    pub draft: Option<&'a Attempt>,
}

impl Ask<'_> {
    /// What the draft adds to the payload's size, in tokens.
    pub(crate) fn drafted(&self) -> u64 {
        self.draft.map_or(0, |draft| {
            let shown = draft.shown().iter().map(|(_, text)| text);
            let sent = shown.chain(draft.told());
            sent.map(|text| u64::from(tokens(text.as_str()))).sum()
        })
    }

    /// What it is estimated to cost, in tokens: what is sent, and for a
    /// request weighed in tokens an answer about as long as the message.
    pub(crate) fn cost(&self) -> u64 {
        let texts = self.payload.message.texts.iter();
        let message: u64 = texts
            .map(|text| u64::from(tokens(text.text.as_str())))
            .sum();
        match self.payload.fit.request {
            PerRequest::Tokens(_) => u64::from(self.payload.fit.size) + self.drafted() + message,
            PerRequest::Chars(_) => message,
        }
    }
}

/// What an engine answers to the asks of one call.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Proposed {
    /// A proposal for each ask, in their order, or why there is none.
    pub answers: Vec<Result<Proposal, EngineError>>,
    /// What the call cost in all, in tokens, whatever came of it: as the
    /// service counted them, or as they are estimated where it does not say.
    pub spent: u64,
}

lunarlight_port::port! {
    /// Something that proposes translations.
    ///
    /// A plain trait whose method returns a `Send` future and names no
    /// runtime, so one implementation serves the binary and a Worker alike.
    pub trait Engine: Sync {
        /// Its id in `reef.toml`.
        fn id(&self) -> &str => id_erased;

        /// What kind it is.
        fn kind(&self) -> Kind => kind_erased;

        /// What makes its answers differ from those of the same engine set up
        /// otherwise: the model, the API's version, the settings that change a
        /// translation. Part of the cache's key.
        fn version(&self) -> String => version_erased;

        /// A proposal for each of `asks`, in their order.
        fn propose(&self, asks: &[Ask<'_>]) -> impl Future<Output = Proposed> + Send => propose_boxed;
    }
    /// [`Engine`] as a trait object, for a host that chooses its engines
    /// as it runs: every `Engine` is one.
    pub trait DynEngine;
}
