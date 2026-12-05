//! Placeholders, markup and numbers, taken out of a text before it is compared.
//!
//! `Hello :name` and `Hello :user` say the same, and a memory that has the one
//! should offer it for the other with the placeholder put back. So each text
//! is read as text with **slots** in it: the bytes of a placeholder, a tag or a
//! number. Two texts are compared with every slot as one token of its kind,
//! and a suggestion is written with the slots of the text that asked.
//!
//! A plain text is scanned for the placeholders the catalog formats Reef reads
//! write. An ICU or `MessageFormat` 2 text is read by `lunarlight-messageformat`,
//! and its slots are the names of its variables, its markup, and the tags and
//! numbers in its text, so the syntax around them stays text and is compared
//! as such. A text that does not parse is scanned as a plain one.

use std::ops::Range;

use lunarlight_messageformat as mf;
use reef_model::Syntax;

/// What a slot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SlotKind {
    /// A placeholder: `:name`, `{name}`, `{{name}}`, `%s`, `@:key`, or the
    /// name of a variable in an ICU or `MessageFormat` 2 text.
    Placeholder,
    /// A tag that opens: `<b>`, `<1>`, `{#link}`.
    Open,
    /// A tag that closes: `</b>`, `{/link}`.
    Close,
    /// A tag that stands alone: `<br/>`, `{#img/}`.
    Standalone,
    /// A number written in digits.
    Number,
}

impl SlotKind {
    /// The character it is compared as. Each is from the private use area, so
    /// no text writes it by accident.
    #[must_use]
    pub const fn token(self) -> char {
        match self {
            Self::Placeholder => '\u{E000}',
            Self::Open => '\u{E001}',
            Self::Close => '\u{E002}',
            Self::Standalone => '\u{E003}',
            Self::Number => '\u{E004}',
        }
    }
}

/// One slot of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    /// What it holds.
    pub kind: SlotKind,
    /// Its bytes in the text.
    pub range: Range<usize>,
}

/// A text, read as text and slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Abstracted {
    text: String,
    slots: Vec<Slot>,
}

impl Abstracted {
    /// `text`, written in `syntax`, read as text and slots.
    #[must_use]
    pub fn of(text: &str, syntax: Syntax) -> Self {
        let parsed = match syntax {
            Syntax::Plain => None,
            Syntax::Icu => parsed(text, mf::Syntax::One),
            Syntax::Mf2 => parsed(text, mf::Syntax::Two),
        };
        let slots = parsed.unwrap_or_else(|| {
            let mut slots = Vec::new();
            scan(text, 0, true, &mut slots);
            slots
        });
        Self {
            text: text.to_owned(),
            slots,
        }
    }

    /// The text, as it was written.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Its slots, in the order of the text. They do not overlap.
    #[must_use]
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// What the slot `index` holds, as it is written.
    #[must_use]
    pub fn written(&self, index: usize) -> &str {
        let range = self.slots.get(index).map(|slot| slot.range.clone());
        range
            .and_then(|range| self.text.get(range))
            .unwrap_or_default()
    }

    /// The text with every slot as its kind's token.
    #[must_use]
    pub fn skeleton(&self) -> String {
        self.pieces()
            .map(|piece| match piece {
                Piece::Text(text) => text.to_owned(),
                Piece::Slot(_, slot) => slot.kind.token().to_string(),
            })
            .collect()
    }

    /// The skeleton as it is compared: in lower case, with each run of white
    /// space as one space and none at either end.
    #[must_use]
    pub fn normal(&self) -> Vec<char> {
        let mut normal = Vec::new();
        let mut space = false;
        for character in self.skeleton().chars() {
            if character.is_whitespace() {
                space = !normal.is_empty();
                continue;
            }
            if space {
                normal.push(' ');
                space = false;
            }
            normal.extend(character.to_lowercase());
        }
        normal
    }

    /// The text with each slot that `replace` answers for written as it says.
    /// Without any, it is the text as it was written.
    #[must_use]
    pub fn with<'r>(&self, mut replace: impl FnMut(usize) -> Option<&'r str>) -> String {
        let mut text = String::with_capacity(self.text.len());
        for piece in self.pieces() {
            match piece {
                Piece::Text(between) => text.push_str(between),
                Piece::Slot(index, slot) => match replace(index) {
                    Some(instead) => text.push_str(instead),
                    None => text.push_str(self.text.get(slot.range.clone()).unwrap_or_default()),
                },
            }
        }
        text
    }

    /// The text between the slots, and the slots, in order.
    fn pieces(&self) -> impl Iterator<Item = Piece<'_>> {
        let mut at = 0;
        let mut pieces = Vec::with_capacity(self.slots.len() * 2 + 1);
        for (index, slot) in self.slots.iter().enumerate() {
            pieces.push(Piece::Text(
                self.text.get(at..slot.range.start).unwrap_or_default(),
            ));
            pieces.push(Piece::Slot(index, slot));
            at = slot.range.end;
        }
        pieces.push(Piece::Text(self.text.get(at..).unwrap_or_default()));
        pieces.into_iter()
    }
}

enum Piece<'a> {
    Text(&'a str),
    Slot(usize, &'a Slot),
}

/// The slots of a message `lunarlight-messageformat` reads, or `None` when it
/// does not read it.
fn parsed(text: &str, syntax: mf::Syntax) -> Option<Vec<Slot>> {
    let message = mf::Message::parse(text, syntax).ok()?;
    let mut slots = Vec::new();
    for declaration in message.declarations() {
        variable(text, &declaration.value, &mut slots);
    }
    pattern(text, message.pattern(), &mut slots);
    slots.sort_by_key(|slot| (slot.range.start, slot.range.end));
    // A plural with an offset is chosen by two expressions with one span.
    let mut end = 0;
    slots.retain(|slot| {
        let apart = slot.range.start >= end;
        end = end.max(slot.range.end);
        apart
    });
    Some(slots)
}

fn pattern(text: &str, parts: &[mf::Part], slots: &mut Vec<Slot>) {
    for part in parts {
        match part {
            mf::Part::Text(written) => {
                let inside = text.get(written.span.clone()).unwrap_or_default();
                scan(inside, written.span.start, false, slots);
            }
            mf::Part::Expression(expression) => variable(text, expression, slots),
            mf::Part::Markup(markup) => slots.push(Slot {
                kind: match markup.kind {
                    mf::MarkupKind::Open => SlotKind::Open,
                    mf::MarkupKind::Close => SlotKind::Close,
                    mf::MarkupKind::Standalone => SlotKind::Standalone,
                },
                range: markup.span.clone(),
            }),
            mf::Part::Select(select) => {
                for selector in &select.selectors {
                    variable(text, selector, slots);
                }
                for variant in &select.variants {
                    pattern(text, &variant.pattern, slots);
                }
            }
        }
    }
}

/// The name of the variable `expression` is about, where its span has it. A
/// `#` in a plural has none, and stays text.
fn variable(text: &str, expression: &mf::Expression, slots: &mut Vec<Slot>) {
    let Some(mf::Operand::Variable(name)) = &expression.operand else {
        return;
    };
    let written = text.get(expression.span.clone()).unwrap_or_default();
    let found = written.match_indices(name.as_str()).find(|(at, _)| {
        let before = written
            .get(..*at)
            .and_then(|before| before.chars().next_back());
        let after = written
            .get(at + name.len()..)
            .and_then(|after| after.chars().next());
        !before.is_some_and(is_name) && !after.is_some_and(is_name)
    });
    if let Some((at, _)) = found {
        let start = expression.span.start + at;
        slots.push(Slot {
            kind: SlotKind::Placeholder,
            range: start..start + name.len(),
        });
    }
}

/// Whether `character` can be part of a name, so a name found next to it is
/// part of a longer one.
fn is_name(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '.')
}

/// Adds the slots of a plain `text` that starts at `offset`. Placeholders are
/// looked for only where `placeholders` says, because in an ICU text a brace
/// is syntax.
fn scan(text: &str, offset: usize, placeholders: bool, slots: &mut Vec<Slot>) {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if placeholders && bytes.get(at..at + 2) == Some(b"%%") {
            at += 2;
            continue;
        }
        let placeholder = || {
            braces(bytes, at)
                .or_else(|| colon(bytes, at))
                .or_else(|| printf(bytes, at))
                .or_else(|| linked(bytes, at))
        };
        let found = placeholders
            .then(placeholder)
            .flatten()
            .map(|end| (SlotKind::Placeholder, end))
            .or_else(|| tag(bytes, at))
            .or_else(|| number(bytes, at).map(|end| (SlotKind::Number, end)));
        match found {
            Some((kind, end)) => {
                slots.push(Slot {
                    kind,
                    range: offset + at..offset + end,
                });
                at = end;
            }
            None => at += 1,
        }
    }
}

/// The longest placeholder or tag that is read as one, in bytes.
const LONGEST: usize = 128;

fn byte(bytes: &[u8], at: usize) -> u8 {
    bytes.get(at).copied().unwrap_or_default()
}

/// Whether the byte before `at` ends a word, so what starts at `at` is part of
/// it. A byte past ASCII is part of a letter.
fn in_word(bytes: &[u8], at: usize) -> bool {
    at.checked_sub(1)
        .is_some_and(|before| is_word(byte(bytes, before)))
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// The end of the first `close` after `from`, within [`LONGEST`] and on one
/// line, with no `{` before it.
fn closed(bytes: &[u8], from: usize, close: &[u8]) -> Option<usize> {
    let end = bytes.len().min(from + LONGEST);
    let window = bytes.get(from..end)?;
    let found = window
        .windows(close.len())
        .position(|candidate| candidate == close)?;
    let inside = window.get(..found)?;
    let plain = !inside.iter().any(|byte| matches!(byte, b'{' | b'\n'));
    (found > 0 && plain).then_some(from + found + close.len())
}

/// `{{name}}` of i18next, and `{name}` or `{0}`.
fn braces(bytes: &[u8], at: usize) -> Option<usize> {
    if byte(bytes, at) != b'{' {
        return None;
    }
    if byte(bytes, at + 1) == b'{' {
        return closed(bytes, at + 2, b"}}");
    }
    closed(bytes, at + 1, b"}")
}

/// Laravel's `:name`, not inside a word, a time or a `::`.
fn colon(bytes: &[u8], at: usize) -> Option<usize> {
    let after = byte(bytes, at + 1);
    let starts = byte(bytes, at) == b':' && (after.is_ascii_alphabetic() || after == b'_');
    let alone =
        !in_word(bytes, at) && at.checked_sub(1).map(|before| byte(bytes, before)) != Some(b':');
    if !(starts && alone) {
        return None;
    }
    let mut end = at + 1;
    while byte(bytes, end).is_ascii_alphanumeric() || byte(bytes, end) == b'_' {
        end += 1;
    }
    Some(end)
}

/// A `printf` conversion: `%s`, `%1$s`, `%(name)s`, `%.2f`, `%@`. A space is
/// not read as a flag, so `50% off` stays text.
fn printf(bytes: &[u8], at: usize) -> Option<usize> {
    if byte(bytes, at) != b'%' {
        return None;
    }
    let mut end = at + 1;
    let digits = |end: &mut usize| {
        let start = *end;
        while byte(bytes, *end).is_ascii_digit() {
            *end += 1;
        }
        *end > start
    };
    if byte(bytes, end) == b'(' {
        end = closed(bytes, end + 1, b")")?;
    } else {
        let start = end;
        if digits(&mut end) && byte(bytes, end) == b'$' {
            end += 1;
        } else {
            end = start;
        }
    }
    while matches!(byte(bytes, end), b'-' | b'+' | b'#' | b'0') {
        end += 1;
    }
    digits(&mut end);
    if byte(bytes, end) == b'.' {
        end += 1;
        digits(&mut end);
    }
    while matches!(
        byte(bytes, end),
        b'h' | b'l' | b'z' | b'j' | b't' | b'L' | b'q'
    ) {
        end += 1;
    }
    matches!(
        byte(bytes, end),
        b's' | b'd'
            | b'i'
            | b'u'
            | b'f'
            | b'F'
            | b'e'
            | b'E'
            | b'g'
            | b'G'
            | b'x'
            | b'X'
            | b'c'
            | b'@'
    )
    .then_some(end + 1)
}

/// vue-i18n's linked message: `@:common.save`, `@.lower:name`. A full stop
/// at its end ends the sentence, not the key.
fn linked(bytes: &[u8], at: usize) -> Option<usize> {
    if byte(bytes, at) != b'@' || in_word(bytes, at) {
        return None;
    }
    let mut end = at + 1;
    if byte(bytes, end) == b'.' {
        end += 1;
        while byte(bytes, end).is_ascii_lowercase() {
            end += 1;
        }
    }
    if byte(bytes, end) != b':' {
        return None;
    }
    let start = end + 1;
    end = start;
    while byte(bytes, end).is_ascii_alphanumeric() || matches!(byte(bytes, end), b'_' | b'.' | b'-')
    {
        end += 1;
    }
    while end > start && byte(bytes, end - 1) == b'.' {
        end -= 1;
    }
    (end > start).then_some(end)
}

/// An HTML or XML tag, or one of i18next's numbered `<1>`.
fn tag(bytes: &[u8], at: usize) -> Option<(SlotKind, usize)> {
    if byte(bytes, at) != b'<' {
        return None;
    }
    let close = byte(bytes, at + 1) == b'/';
    let name = at + 1 + usize::from(close);
    if !byte(bytes, name).is_ascii_alphanumeric() {
        return None;
    }
    let end = bytes.len().min(at + LONGEST);
    let window = bytes.get(name..end)?;
    let length = window.iter().position(|byte| matches!(byte, b'<' | b'>'))?;
    let end = name + length;
    if byte(bytes, end) != b'>' {
        return None;
    }
    let kind = if close {
        SlotKind::Close
    } else if byte(bytes, end - 1) == b'/' {
        SlotKind::Standalone
    } else {
        SlotKind::Open
    };
    Some((kind, end + 1))
}

/// A number in digits, with `.` or `,` between groups, that is not part of a
/// word: `3` in `3 files`, not in `MP3` or `3rd`.
fn number(bytes: &[u8], at: usize) -> Option<usize> {
    if !byte(bytes, at).is_ascii_digit() || in_word(bytes, at) {
        return None;
    }
    let mut end = at;
    loop {
        while byte(bytes, end).is_ascii_digit() {
            end += 1;
        }
        let separated = matches!(byte(bytes, end), b'.' | b',');
        if !(separated && byte(bytes, end + 1).is_ascii_digit()) {
            break;
        }
        end += 1;
    }
    let after = byte(bytes, end);
    (!(after.is_ascii_alphanumeric() || after == b'_')).then_some(end)
}

#[cfg(test)]
mod tests;
