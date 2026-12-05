//! A memory, written as a TMX 1.4b document.

use std::fmt::Write;

use reef_model::{Message, Syntax, Variant, When};

use crate::memory::Memory;
use crate::slots::{Abstracted, SlotKind};
use crate::unit::{Origin, Unit};
use crate::when;

/// A memory as TMX.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export<'m> {
    /// The document.
    pub text: String,
    /// The units that were left out, because a text holds a character XML
    /// cannot: a control character other than a tab or a line break.
    pub left_out: Vec<&'m Unit>,
}

/// `memory` as a TMX 1.4b document, its units in the order of
/// [`Memory::compacted`].
#[must_use]
pub fn export(memory: &Memory) -> Export<'_> {
    let mut text =
        String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tmx version=\"1.4\">\n");
    let _ = writeln!(
        text,
        "  <header creationtool=\"Reef\" creationtoolversion=\"{}\" segtype=\"sentence\" o-tmf=\"reef\" adminlang=\"en\" srclang=\"{}\" datatype=\"plaintext\"/>",
        env!("CARGO_PKG_VERSION"),
        memory.source(),
    );
    text.push_str("  <body>\n");
    let mut left_out = Vec::new();
    for (number, unit) in memory.sorted().into_iter().enumerate() {
        let texts = unit.source.variants.iter().chain(&unit.target.variants);
        if !texts.clone().all(|variant| variant.text.chars().all(fits)) {
            left_out.push(unit);
            continue;
        }
        let single = |message: &Message| matches!(message.variants.as_slice(), [only] if only.when.is_empty());
        if single(&unit.source) && single(&unit.target) {
            tu(&mut text, memory, unit, None);
            continue;
        }
        let mut conditions: Vec<&[When]> = Vec::new();
        for variant in texts {
            if !conditions.contains(&variant.when.as_slice()) {
                conditions.push(&variant.when);
            }
        }
        let group = (number + 1).to_string();
        for condition in conditions {
            tu(&mut text, memory, unit, Some((group.as_str(), condition)));
        }
    }
    text.push_str("  </body>\n</tmx>\n");
    Export { text, left_out }
}

/// Adds the `<tu>` of `unit`, or of its texts for one condition when they
/// are one of a `group`.
fn tu(text: &mut String, memory: &Memory, unit: &Unit, group: Option<(&str, &[When])>) {
    let date = unit.at.strftime("%Y%m%dT%H%M%SZ");
    let _ = write!(text, "    <tu creationdate=\"{date}\"");
    if let Origin::Human(Some(who)) = &unit.origin {
        let _ = write!(text, " creationid=\"{}\"", escaped(who, true));
    }
    text.push_str(">\n");
    if let Some(note) = &unit.note {
        let _ = writeln!(text, "      <note>{}</note>", escaped(note, false));
    }
    let mut prop = |kind: &str, value: &str| {
        let _ = writeln!(
            text,
            "      <prop type=\"x-reef-{kind}\">{}</prop>",
            escaped(value, false)
        );
    };
    prop("origin", &unit.origin.to_string());
    if let Some(key) = &unit.key {
        prop("key", key.as_str());
    }
    if let Some(state) = &unit.state {
        prop("state", state.as_str());
    }
    match unit.source.syntax {
        Syntax::Plain => {}
        Syntax::Icu => prop("syntax", "icu"),
        Syntax::Mf2 => prop("syntax", "mf2"),
    }
    if let Some((group, condition)) = group {
        let place = |message: &Message| {
            let at = message
                .variants
                .iter()
                .position(|variant| variant.when == condition);
            at.map_or_else(|| "-".to_owned(), |at| at.to_string())
        };
        prop("unit", group);
        prop("when", &when::write(condition));
        prop(
            "order",
            &format!("{},{}", place(&unit.source), place(&unit.target)),
        );
    }
    let condition = group.map_or(&[][..], |(_, condition)| condition);
    let sides = [
        (memory.source(), &unit.source),
        (memory.target(), &unit.target),
    ];
    for (locale, message) in sides {
        let Some(variant) = message
            .variants
            .iter()
            .find(|variant| variant.when == condition)
        else {
            continue;
        };
        let _ = writeln!(
            text,
            "      <tuv xml:lang=\"{locale}\"><seg>{}</seg></tuv>",
            segment(variant, message.syntax)
        );
    }
    text.push_str("    </tu>\n");
}

/// Whether XML 1.0 can hold `character`.
fn fits(character: char) -> bool {
    !matches!(character, '\u{0}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}')
}

/// `text` as XML text, or as an attribute's value when `attribute` says. A
/// carriage return is written as a reference, which XML keeps.
fn escaped(text: &str, attribute: bool) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '\r' => escaped.push_str("&#13;"),
            '"' if attribute => escaped.push_str("&quot;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// The content of a `<seg>`: the text, with each placeholder of a plain text
/// as a `<ph>` and each tag as a `<bpt>` and `<ept>`, or a `<ph>` when it does
/// not open and close in this text.
fn segment(variant: &Variant, syntax: Syntax) -> String {
    let text = Abstracted::of(&variant.text, syntax);
    let pairs = paired(&text);
    let mut segment = String::new();
    let mut at = 0;
    let mut x = 0;
    for (index, slot) in text.slots().iter().enumerate() {
        segment.push_str(&escaped(
            text.text().get(at..slot.range.start).unwrap_or_default(),
            false,
        ));
        let code = escaped(text.written(index), false);
        let pair = pairs
            .iter()
            .position(|(open, close)| *open == index || *close == index);
        match (slot.kind, pair) {
            (SlotKind::Open, Some(i)) => {
                x += 1;
                let _ = write!(segment, "<bpt i=\"{}\" x=\"{x}\">{code}</bpt>", i + 1);
            }
            (SlotKind::Close, Some(i)) => {
                let _ = write!(segment, "<ept i=\"{}\">{code}</ept>", i + 1);
            }
            (SlotKind::Placeholder, _) if syntax != Syntax::Plain => segment.push_str(&code),
            (SlotKind::Number, _) => segment.push_str(&code),
            _ => {
                x += 1;
                let _ = write!(segment, "<ph x=\"{x}\">{code}</ph>");
            }
        }
        at = slot.range.end;
    }
    segment.push_str(&escaped(text.text().get(at..).unwrap_or_default(), false));
    segment
}

/// The tags of `text` that open and close in it, as the indexes of the slot
/// that opens and the one that closes.
fn paired(text: &Abstracted) -> Vec<(usize, usize)> {
    let mut open: Vec<usize> = Vec::new();
    let mut pairs = Vec::new();
    for (index, slot) in text.slots().iter().enumerate() {
        match slot.kind {
            SlotKind::Open => open.push(index),
            SlotKind::Close => pairs.extend(open.pop().map(|opened| (opened, index))),
            _ => {}
        }
    }
    pairs
}
