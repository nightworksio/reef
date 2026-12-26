//! What of a message's text a translation keeps as it is written.
//!
//! A text is read twice. The format of its catalog says how it writes a
//! placeholder, and `lunarlight-messageformat` reads one as the program that
//! shows the message does: `$t(terms)` in i18next, `%#@files@` in a
//! `.stringsdict`, `%1$,d` on Android. Beside that it is scanned, as every
//! text is for its [`Abstracted`] slots, for tags and for what any format
//! writes: a project may have set its library to other delimiters than its
//! format's own.

use std::cmp::Reverse;

use lunarlight_messageformat::placeholder::{Placeholder, Style};
use reef_model::Syntax;

use crate::{Abstracted, Slot, SlotKind};

/// The slots of `text` a translation keeps, in order: its placeholders, as
/// [`SlotKind::Placeholder`], and its tags. A number is none of them. None
/// overlaps another: one within another is kept with it, as the kind of the
/// one that starts first.
#[must_use]
pub fn kept(text: &str, syntax: Syntax, style: Option<Style>) -> Vec<Slot> {
    let read = style.and_then(|style| style.find(text).ok());
    let mut found: Vec<Slot> = read
        .into_iter()
        .flatten()
        .map(|Placeholder { span, .. }| Slot {
            kind: SlotKind::Placeholder,
            range: span,
        })
        .collect();
    let slots = Abstracted::of(text, syntax).slots().to_vec();
    found.extend(
        slots
            .into_iter()
            .filter(|slot| slot.kind != SlotKind::Number),
    );
    found.sort_by_key(|slot| (slot.range.start, Reverse(slot.range.end)));
    let mut kept: Vec<Slot> = Vec::new();
    for slot in found {
        match kept.last_mut() {
            Some(last) if slot.range.start < last.range.end => {
                last.range.end = last.range.end.max(slot.range.end);
            }
            _ => kept.push(slot),
        }
    }
    kept
}

#[cfg(test)]
mod tests;
