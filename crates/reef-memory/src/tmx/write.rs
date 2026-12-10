//! A memory, written as a TMX 1.4b document.

use std::fmt::Write;

use lunarlight_xml::{Escape, Quote, Unwritable};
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
    /// The units that are not in the document, because XML cannot hold them.
    pub left_out: Vec<LeftOut<'m>>,
}

/// A unit XML cannot hold, because something it says has a character that
/// cannot be written in any way: a control character other than a tab or a
/// line break. It is told here rather than written without the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftOut<'m> {
    /// The unit.
    pub unit: &'m Unit,
    /// The first such character in it.
    pub character: char,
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
        match written(memory, unit, number + 1) {
            Ok(unit) => text.push_str(&unit),
            Err(error) => left_out.push(LeftOut {
                unit,
                character: error.char(),
            }),
        }
    }
    text.push_str("  </body>\n</tmx>\n");
    Export { text, left_out }
}

/// The `<tu>` of `unit`, the `number`th of `memory`, or one for each condition
/// of its texts when it has variants.
fn written(memory: &Memory, unit: &Unit, number: usize) -> Result<String, Unwritable> {
    let mut text = String::new();
    let single =
        |message: &Message| matches!(message.variants.as_slice(), [only] if only.when.is_empty());
    if single(&unit.source) && single(&unit.target) {
        tu(&mut text, memory, unit, None)?;
        return Ok(text);
    }
    let mut conditions: Vec<&[When]> = Vec::new();
    for variant in unit.source.variants.iter().chain(&unit.target.variants) {
        if !conditions.contains(&variant.when.as_slice()) {
            conditions.push(&variant.when);
        }
    }
    let group = number.to_string();
    for condition in conditions {
        tu(&mut text, memory, unit, Some((group.as_str(), condition)))?;
    }
    Ok(text)
}

/// Adds the `<tu>` of `unit`, or of its texts for one condition when they
/// are one of a `group`.
fn tu(
    text: &mut String,
    memory: &Memory,
    unit: &Unit,
    group: Option<(&str, &[When])>,
) -> Result<(), Unwritable> {
    let date = unit.at.strftime("%Y%m%dT%H%M%SZ");
    let _ = write!(text, "    <tu creationdate=\"{date}\"");
    if let Origin::Human(Some(who)) = &unit.origin {
        let _ = write!(
            text,
            " creationid=\"{}\"",
            ESCAPE.attribute(who, Quote::Double)?
        );
    }
    text.push_str(">\n");
    if let Some(note) = &unit.note {
        let _ = writeln!(text, "      <note>{}</note>", ESCAPE.text(note)?);
    }
    let mut prop = |kind: &str, value: &str| {
        let value = ESCAPE.text(value)?;
        let _ = writeln!(text, "      <prop type=\"x-reef-{kind}\">{value}</prop>");
        Ok(())
    };
    prop("origin", &unit.origin.to_string())?;
    if let Some(key) = &unit.key {
        prop("key", key.as_str())?;
    }
    if let Some(state) = &unit.state {
        prop("state", state.as_str())?;
    }
    match unit.source.syntax {
        Syntax::Plain => {}
        Syntax::Icu => prop("syntax", "icu")?,
        Syntax::Mf2 => prop("syntax", "mf2")?,
    }
    if let Some((group, condition)) = group {
        let place = |message: &Message| {
            let at = message
                .variants
                .iter()
                .position(|variant| variant.when == condition);
            at.map_or_else(|| "-".to_owned(), |at| at.to_string())
        };
        prop("unit", group)?;
        prop("when", &when::write(condition))?;
        prop(
            "order",
            &format!("{},{}", place(&unit.source), place(&unit.target)),
        )?;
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
            segment(variant, message.syntax)?
        );
    }
    text.push_str("    </tu>\n");
    Ok(())
}

/// How a text and a value are written: with `>` as `&gt;` throughout, as
/// TMX tools write it, so that `<b>` in a segment reads `&lt;b&gt;`.
const ESCAPE: Escape = Escape::new().greater(true);

/// The content of a `<seg>`: the text, with each placeholder of a plain text
/// as a `<ph>` and each tag as a `<bpt>` and `<ept>`, or a `<ph>` when it does
/// not open and close in this text.
fn segment(variant: &Variant, syntax: Syntax) -> Result<String, Unwritable> {
    let text = Abstracted::of(&variant.text, syntax);
    let pairs = paired(&text);
    let mut segment = String::new();
    let mut at = 0;
    let mut x = 0;
    for (index, slot) in text.slots().iter().enumerate() {
        segment.push_str(&ESCAPE.text(text.text().get(at..slot.range.start).unwrap_or_default())?);
        let code = ESCAPE.text(text.written(index))?;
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
    segment.push_str(&ESCAPE.text(text.text().get(at..).unwrap_or_default())?);
    Ok(segment)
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
