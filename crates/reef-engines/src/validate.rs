//! What is checked before a proposal becomes a translation (AGENTS.md,
//! rule 3).
//!
//! A proposal is held to the message it translates, as the payload describes
//! it, by the rules of `reef-checks`, which `reef check` holds a catalog to as
//! well: a text for each condition the target language needs, the plural
//! categories of that language, the placeholders and tags of the source,
//! syntax that reads, the length its place takes, and what the project's
//! glossary and style guide ask, whether or not the engine was told of them.
//! Each problem is a check result, of the check `reef.toml` sets its severity
//! by, so a project that lets a locale warn of its plurals has them warned of
//! here too. A text that is absent or empty always fails. A second text for a
//! condition, or one for a condition that is not asked for, fails `plurals`
//! or `syntax`, and what it says is held to the source as every other text
//! is.

use reef_checks::{Guides, Original, Said, conditions};
use reef_config::Checks;
use reef_context::{Clean, Payload, PlaceholderKind};
use reef_formats::{Library, Limit};
use reef_model::Variant;

use crate::proposal::Proposal;

pub use reef_checks::Problem;

/// A proposal that passed the checks: the only way to a text that may be
/// written into a catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    texts: Vec<Said>,
    engine: String,
    confidence: Option<u8>,
    note: Option<String>,
    warnings: Vec<Problem>,
}

impl Translation {
    /// A text for each condition the target language needs, in the order the
    /// message has them.
    #[must_use]
    pub fn texts(&self) -> &[Said] {
        &self.texts
    }

    /// The texts as the variants of a message.
    #[must_use]
    pub fn variants(&self) -> Vec<Variant> {
        let texts = self.texts.iter();
        texts
            .map(|said| Variant {
                when: conditions(&said.when),
                text: said.text.clone(),
            })
            .collect()
    }

    /// Who proposed it: an engine's id, or `tm-exact`.
    #[must_use]
    pub fn engine(&self) -> &str {
        &self.engine
    }

    /// How sure the engine was, from 0 to 100, where it said.
    #[must_use]
    pub fn confidence(&self) -> Option<u8> {
        self.confidence
    }

    /// What the engine said a reviewer should know.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// What the checks warned of, without failing it.
    #[must_use]
    pub fn warnings(&self) -> &[Problem] {
        &self.warnings
    }

    /// `texts`, which `by` wrote and the checks passed, warning of
    /// `warnings`: a person's translation, held to the checks a catalog is.
    pub(crate) const fn written(texts: Vec<Said>, by: String, warnings: Vec<Problem>) -> Self {
        Self {
            texts,
            engine: by,
            confidence: None,
            note: None,
            warnings,
        }
    }

    /// The same translation, warned of `more` as well: what a check outside
    /// these found, without failing it.
    #[must_use]
    pub(crate) fn warned(mut self, more: Vec<Problem>) -> Self {
        self.warnings.extend(more);
        self
    }
}

/// `proposal` as a translation of `payload`'s message, when nothing in it
/// fails the gate, nor what `guides` ask of it.
///
/// # Errors
///
/// Every problem found, warnings included, when one of them fails it.
pub fn accept(
    payload: &Payload,
    proposal: Proposal,
    guides: Guides<'_>,
    checks: &Checks,
) -> Result<Translation, Vec<Problem>> {
    let problems = validate(payload, &proposal.texts, guides, checks);
    if problems.iter().any(Problem::blocks) {
        return Err(problems);
    }
    Ok(translation(payload, proposal, problems))
}

/// `proposal`, which passed, with its texts in the order of the message.
pub(crate) fn translation(
    payload: &Payload,
    proposal: Proposal,
    warnings: Vec<Problem>,
) -> Translation {
    let texts = expected(payload).into_iter().filter_map(|when| {
        let given = proposal.texts.iter();
        given.into_iter().find(|said| said.when == when).cloned()
    });
    Translation {
        texts: texts.collect(),
        engine: proposal.engine,
        confidence: proposal.confidence,
        note: proposal.note,
        warnings,
    }
}

/// What is wrong with `texts` as a translation of `payload`'s message, by the
/// rules every message is held to and by what `guides` ask of it.
#[must_use]
pub fn validate(
    payload: &Payload,
    texts: &[Said],
    guides: Guides<'_>,
    checks: &Checks,
) -> Vec<Problem> {
    validate_by(payload, None, texts, guides, checks)
}

/// The same, and by what the `library` that shows the message asks of it,
/// where its format has one.
pub(crate) fn validate_by(
    payload: &Payload,
    library: Option<&Library>,
    texts: &[Said],
    guides: Guides<'_>,
    checks: &Checks,
) -> Vec<Problem> {
    let original = Original {
        library: library.cloned(),
        ..original(payload)
    };
    let mut problems = reef_checks::validate(&original, texts, checks);
    problems.extend(reef_checks::guided(&original, texts, guides, checks));
    problems
}

/// The conditions a translation needs a text for: the message's, with each
/// plural or ordinal category for those of the target language.
pub(crate) fn expected(payload: &Payload) -> Vec<String> {
    original(payload).expected()
}

/// The message of `payload`, as the checks hold a translation to it: its
/// texts and placeholders as the payload has them, redacted, and the most
/// characters a translation may have.
fn original(payload: &Payload) -> Original {
    let message = &payload.message;
    let texts = message.texts.iter().map(|text| {
        let when = text.when.as_ref().map_or("", Clean::as_str);
        Said::new(when, text.text.as_str())
    });
    let values = message
        .placeholders
        .iter()
        .filter(|placeholder| placeholder.kind == PlaceholderKind::Value)
        .map(|placeholder| placeholder.written.as_str().to_owned());
    let limit = payload
        .max_length
        .map(|most| Limit::characters(usize::try_from(most).unwrap_or(usize::MAX)));
    Original {
        into: payload.into.clone(),
        syntax: message.syntax,
        writes: message.writes,
        texts: texts.collect(),
        values: values.collect(),
        passed: Vec::new(),
        handed: false,
        plurals: message.plurals.clone(),
        ordinals: message.ordinals.clone(),
        // An engine answers each form it is asked for.
        one_for_all: false,
        limit,
        library: None,
    }
}
