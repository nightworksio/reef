//! Dropping context until a payload fits its request's budget.
//!
//! A payload is weighed as its audience is sent it: a language model's as the
//! longer of its text and its JSON, a translation API's as its texts and its
//! context. While it is over the budget, one piece goes at a time, in the
//! order of [`Part`]. Nothing here depends on anything but the payload, so the
//! same payload always comes out the same.

use reef_config::PerRequest;

use crate::payload::{Part, Payload, budget};
use crate::plan::Plan;
use crate::render;

/// `payload`, with what was dropped to fit `plan`'s request.
pub(crate) fn fit(mut payload: Payload, plan: &Plan) -> Payload {
    loop {
        let size = weigh(&payload, plan);
        payload.fit.size = size;
        if size <= budget(plan.request) {
            break;
        }
        let Some(part) = drop_one(&mut payload) else {
            break;
        };
        payload.fit.dropped.push(part);
    }
    payload
}

/// What `payload` costs, in the unit of `plan`'s request.
fn weigh(payload: &Payload, plan: &Plan) -> u32 {
    let unit = |text: &str| match plan.request {
        PerRequest::Tokens(_) => tokens(text),
        PerRequest::Chars(_) => chars(text),
    };
    if plan.audience.llm() {
        let text = unit(render::text(payload).as_str());
        text.max(unit(render::json(payload).as_str()))
    } else {
        let sent = render::mt(payload);
        let texts = sent.texts.iter().map(|text| unit(text.as_str()));
        let context = sent.context.map_or(0, |context| unit(context.as_str()));
        texts.fold(context, u32::saturating_add)
    }
}

/// How many characters `text` has.
pub(crate) fn chars(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

/// How many tokens `text` is, as an estimate that errs high: a token for each
/// four bytes of ASCII, and one for each other character. No tokenizer of any
/// engine is asked, so the estimate is the same everywhere, and a run's
/// budget is counted the way a request's is.
#[must_use]
pub fn tokens(text: &str) -> u32 {
    let ascii = text.bytes().filter(u8::is_ascii).count();
    let other = text
        .chars()
        .filter(|character| !character.is_ascii())
        .count();
    u32::try_from(ascii.div_ceil(4) + other).unwrap_or(u32::MAX)
}

/// Drops the piece of lowest value, and says which kind it was, or `None`
/// when nothing is left that may be dropped.
fn drop_one(payload: &mut Payload) -> Option<Part> {
    if payload.neighbours.pop().is_some() {
        return Some(Part::Neighbour);
    }
    let shown = payload.usages.iter_mut().rev();
    if let Some(place) = shown.into_iter().find(|place| place.snippet.is_some()) {
        place.snippet = None;
        return Some(Part::Snippet);
    }
    let style = payload.style.as_mut();
    if style.and_then(|style| style.guidance.take()).is_some() {
        return Some(Part::Guidance);
    }
    if payload.memory.pop().is_some() {
        return Some(Part::Suggestion);
    }
    let style = payload.style.as_mut();
    if style.and_then(|style| style.rules.pop()).is_some() {
        return Some(Part::Rule);
    }
    if payload.usages.pop().is_some() {
        return Some(Part::Usage);
    }
    let style = payload.style.as_mut();
    if style.and_then(|style| style.tone.take()).is_some() {
        return Some(Part::Tone);
    }
    payload.file.take().map(|_| Part::File)
}

#[cfg(test)]
mod tests;
