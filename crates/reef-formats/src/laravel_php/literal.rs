//! PHP's string literals: what each piece of one stands for, and how a text is
//! written as one.

use std::ops::Range;

use lunarlight_facts::Quote;

/// How a file puts its texts in quotes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Quoting {
    /// Whether it puts them in double quotes.
    double: bool,
    /// Whether a text with an apostrophe is in double quotes, so that it
    /// needs no escape.
    apostrophes: bool,
}

impl Quoting {
    /// How the texts of a file are quoted: each literal's quotes and text.
    pub(super) fn of<'t>(literals: impl Iterator<Item = (Quote, &'t str)>) -> Self {
        let (mut single, mut double, mut apostrophes) = (0_usize, 0_usize, false);
        for (quote, text) in literals {
            match quote {
                Quote::Single => single += 1,
                Quote::Double => {
                    double += 1;
                    apostrophes |= text.contains('\'');
                }
                _ => {}
            }
        }
        Self {
            double: double > single,
            apostrophes,
        }
    }

    /// `text`, written as the file writes a text.
    pub(super) fn quoted(self, text: &str) -> String {
        if self.double || (self.apostrophes && text.contains('\'')) {
            format!("\"{}\"", escaped(text, Quote::Double))
        } else {
            format!("'{}'", escaped(text, Quote::Single))
        }
    }
}

/// The literal `written`, which says `old` between the quotes of `quote`,
/// changed to say `new`. The pieces at its start and end that stay the same
/// are kept as they are written, escapes and all.
pub(super) fn changed(
    written: &str,
    quote: Quote,
    old: &str,
    new: &str,
    quoting: Quoting,
) -> String {
    let rewritten = || match quote {
        Quote::Single | Quote::Double => {
            let mark = if quote == Quote::Single { '\'' } else { '"' };
            format!("{mark}{}{mark}", escaped(new, quote))
        }
        _ => quoting.quoted(new),
    };
    let read = pieces(written, quote).filter(|(_, pieces)| said(pieces) == old);
    let Some((inside, written_pieces)) = read else {
        return rewritten();
    };
    let (mut first, mut before) = (0, 0);
    while let Some((_, text)) = written_pieces.get(first)
        && new
            .get(before..)
            .is_some_and(|rest| rest.starts_with(text.as_str()))
    {
        before += text.len();
        first += 1;
    }
    let (mut last, mut after) = (written_pieces.len(), new.len());
    while last > first
        && let Some((_, text)) = written_pieces.get(last - 1)
        && after >= before + text.len()
        && new
            .get(..after)
            .is_some_and(|rest| rest.ends_with(text.as_str()))
    {
        after -= text.len();
        last -= 1;
    }
    let from = written_pieces
        .get(first)
        .map_or(inside.end, |(at, _)| at.start);
    let to = written_pieces
        .get(last.wrapping_sub(1))
        .filter(|_| last > first)
        .map_or(from, |(at, _)| at.end);
    let middle = escaped(new.get(before..after).unwrap_or_default(), quote);
    let made = [
        written.get(..from),
        Some(middle.as_str()),
        written.get(to..),
    ];
    let made: String = made.into_iter().flatten().collect();
    // An escape that the change put beside another may read as one more.
    match pieces(&made, quote) {
        Some((_, read)) if said(&read) == new => made,
        _ => rewritten(),
    }
}

/// Each piece of a literal: where it is written, and what it stands for.
type Pieces = Vec<(Range<usize>, String)>;

/// What the pieces say together.
fn said(pieces: &[(Range<usize>, String)]) -> String {
    pieces.iter().map(|(_, text)| text.as_str()).collect()
}

/// `text`, escaped to stand between the quotes of `quote`.
fn escaped(text: &str, quote: Quote) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match (quote, character) {
            (Quote::Single, '\\' | '\'') | (Quote::Double, '\\' | '"' | '$') => {
                escaped.push('\\');
                escaped.push(character);
            }
            (Quote::Single, _) => escaped.push(character),
            (_, '\n') => escaped.push_str("\\n"),
            (_, '\r') => escaped.push_str("\\r"),
            (_, '\t') => escaped.push_str("\\t"),
            (_, character) if character.is_control() => {
                escaped.extend(character.escape_unicode());
            }
            (_, character) => escaped.push(character),
        }
    }
    escaped
}

/// Where the inside of a single- or double-quoted literal is, and each of its
/// pieces with what it stands for. None for another literal, or for one with
/// a byte that is not UTF-8 on its own.
fn pieces(written: &str, quote: Quote) -> Option<(Range<usize>, Pieces)> {
    let mark = match quote {
        Quote::Single => '\'',
        Quote::Double => '"',
        _ => return None,
    };
    let start = written.find(mark)? + 1;
    let end = written.len().checked_sub(1).filter(|end| *end >= start)?;
    let inside = written.get(start..end)?;
    let mut pieces = Vec::new();
    let mut rest = inside;
    while let Some(character) = rest.chars().next() {
        let at = start + inside.len() - rest.len();
        let next = rest.chars().nth(1);
        // A quote would end the literal, and a backslash last would take the
        // closing quote as its own.
        let ends = character == mark || (character == '\\' && next.is_none());
        // PHP works out `$name`, `{$…}` and `${…}`, and runs what is inside.
        let works_out = quote == Quote::Double
            && match (character, next) {
                ('$', Some(next)) => interpolates(next),
                ('{', Some(next)) => next == '$',
                _ => false,
            };
        if ends || works_out {
            return None;
        }
        let (length, text) = match (quote, character, next) {
            (Quote::Single, '\\', Some(next @ ('\\' | '\''))) => (2, next.to_string()),
            (Quote::Double, '\\', Some(next)) => escape(rest, next)?,
            _ => (character.len_utf8(), character.to_string()),
        };
        pieces.push((at..at + length, text));
        rest = rest.get(length..)?;
    }
    Some((start..end, pieces))
}

/// Whether PHP reads a `$` before `next` in double quotes as the start of
/// something it works out: a variable, or `${…}`.
fn interpolates(next: char) -> bool {
    next == '{' || next == '_' || next.is_alphabetic() || !next.is_ascii()
}

/// How long the escape at the start of `rest` is, whose second character is
/// `next`, and what it stands for. A backslash that starts no escape is
/// itself.
fn escape(rest: &str, next: char) -> Option<(usize, String)> {
    let simple = match next {
        'n' => Some('\n'),
        't' => Some('\t'),
        'r' => Some('\r'),
        'v' => Some('\u{b}'),
        'e' => Some('\u{1b}'),
        'f' => Some('\u{c}'),
        '\\' | '$' | '"' => Some(next),
        _ => None,
    };
    if let Some(simple) = simple {
        return Some((2, simple.to_string()));
    }
    let digits = |radix: u32, skip: usize, most: usize| {
        let digits = rest.get(skip..).unwrap_or_default();
        let length = digits
            .chars()
            .take(most)
            .take_while(|digit| digit.is_digit(radix))
            .count();
        let value = u32::from_str_radix(digits.get(..length)?, radix).ok()?;
        Some((skip + length, value))
    };
    let code = match next {
        '0'..='7' => digits(8, 1, 3),
        'x' => digits(16, 2, 2),
        'u' if rest.get(2..3) == Some("{") => {
            let close = rest.find('}')?;
            let value = u32::from_str_radix(rest.get(3..close)?, 16).ok()?;
            return Some((close + 1, char::from_u32(value)?.to_string()));
        }
        _ => None,
    };
    match code {
        // PHP keeps the last byte of an octal escape that is too large.
        Some((length, value)) => {
            let byte = u8::try_from(value & 0xff).ok()?;
            byte.is_ascii()
                .then(|| (length, char::from(byte).to_string()))
        }
        None => Some((1, "\\".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small, fixed source of numbers, so that a failure is found again.
    struct Random(u64);

    impl Random {
        fn below(&mut self, bound: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % u64::try_from(bound).unwrap()).unwrap()
        }

        fn text(&mut self, pieces: &[&str]) -> String {
            let length = self.below(9);
            (0..length)
                .map(|_| pieces[self.below(pieces.len())])
                .collect()
        }
    }

    /// Whether PHP would read `literal` otherwise than as the plain text
    /// between its quotes, found without [`pieces`]: a quote or a backslash
    /// that ends it early, or what PHP works out in double quotes.
    fn unsafe_in(literal: &str, quote: Quote) -> bool {
        let mark = if quote == Quote::Single { '\'' } else { '"' };
        let inside = literal
            .strip_prefix(mark)
            .and_then(|inside| inside.strip_suffix(mark));
        let mut characters = inside.expect("it is quoted").chars().peekable();
        let mut found = false;
        while let Some(character) = characters.next() {
            let next = characters.peek().copied();
            let escape = character == '\\' && characters.next().is_some();
            let variable = next.is_some_and(|next| {
                next == '{' || next == '_' || next.is_alphabetic() || !next.is_ascii()
            });
            let works_out =
                (character == '$' && variable) || (character == '{' && next == Some('$'));
            found |=
                !escape && (character == '\\' || character == mark || (mark == '"' && works_out));
        }
        found
    }

    #[test]
    fn a_changed_literal_says_the_new_text_and_nothing_else() {
        let written = [
            "a", "b", "_", " ", "$", "{", "}", "é", "\\\\", "\\$", "\\\"", "\\'", "\\n", "\\q",
            "\\x41", "\\101", "\\u{e9}", "'", "\"",
        ];
        let said = [
            "a", "_", " ", "$", "{", "}", "é", "\\", "\"", "'", "\n", "1", "x", "q",
        ];
        let mut random = Random(0x5afe_5afe_5afe_5afe);
        let mut tried = 0;
        while tried < 20_000 {
            let quote = if random.below(2) == 0 {
                Quote::Single
            } else {
                Quote::Double
            };
            let mark = if quote == Quote::Single { '\'' } else { '"' };
            let literal = format!("{mark}{}{mark}", random.text(&written));
            // Only what a file could hold, which the reader and the scanner
            // agree on.
            let read = pieces(&literal, quote);
            assert_eq!(read.is_none(), unsafe_in(&literal, quote), "{literal}");
            let Some((_, pieces)) = read else {
                continue;
            };
            tried += 1;
            let old = super::said(&pieces);
            let new = random.text(&said);
            let quoting = Quoting {
                double: false,
                apostrophes: false,
            };
            let made = changed(&literal, quote, &old, &new, quoting);
            assert!(!unsafe_in(&made, quote), "{literal} to {new:?} made {made}");
            let read = super::pieces(&made, quote).map(|(_, pieces)| super::said(&pieces));
            assert_eq!(
                read.as_deref(),
                Some(new.as_str()),
                "{literal} to {new:?} made {made}"
            );
        }
    }
}
