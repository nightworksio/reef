//! PHP's string literals: what each piece of one stands for, and how a text is
//! written as one.

use lunarlight_facts::Quote;

use crate::Edits;
use crate::pieces::{Piece, Pieces, Replace};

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
    let read = pieces(written, quote).filter(|read| read.said() == old);
    let Some(read) = read else {
        return rewritten();
    };
    // All of it is in one place, so there is one replacement or none.
    let Ok(Some(Replace { at, text })) = read.replace(new) else {
        return written.to_owned();
    };
    let mut edits = Edits::default();
    edits.replace(at, escaped(&text, quote));
    let made = edits.apply(written);
    // An escape that the change put beside another may read as one more.
    match pieces(&made, quote) {
        Some(read) if read.said() == new => made,
        _ => rewritten(),
    }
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

/// The pieces of what is inside a single- or double-quoted literal, each with
/// what it stands for. None for another literal, or for one with a byte that
/// is not UTF-8 on its own.
fn pieces(written: &str, quote: Quote) -> Option<Pieces> {
    let mark = match quote {
        Quote::Single => '\'',
        Quote::Double => '"',
        _ => return None,
    };
    // PHP lets a `b` stand before the quotes.
    let (before, quoted) = written.split_once(mark)?;
    let inside = quoted.strip_suffix(mark)?;
    let empty = before.len() + mark.len_utf8();
    let mut pieces = Vec::new();
    let mut rest = inside;
    let mut characters = rest.chars();
    while let Some(character) = characters.next() {
        let after = characters.as_str();
        let next = characters.next();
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
        let (text, after) = match (quote, character, next) {
            (Quote::Single, '\\', Some(next @ ('\\' | '\''))) => {
                (next.to_string(), characters.as_str())
            }
            (Quote::Double, '\\', Some(next)) => escape(after, next)?,
            _ => (character.to_string(), after),
        };
        let place = |rest: &str| empty + inside.len() - rest.len();
        pieces.push(Piece {
            at: place(rest)..place(after),
            text,
            place: 0,
        });
        rest = after;
        characters = rest.chars();
    }
    Some(Pieces { pieces, empty })
}

/// Whether PHP reads a `$` before `next` in double quotes as the start of
/// something it works out: a variable, or `${…}`.
fn interpolates(next: char) -> bool {
    next == '{' || next == '_' || next.is_alphabetic() || !next.is_ascii()
}

/// What the escape stands for whose backslash is before `escape` and whose
/// second character is `next`, and what is after it. A backslash that starts
/// no escape is itself.
fn escape(escape: &str, next: char) -> Option<(String, &str)> {
    let after = escape.strip_prefix(next)?;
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
        return Some((simple.to_string(), after));
    }
    // PHP keeps the last byte of an octal escape that is too large, which a
    // text holds only where it is ASCII.
    let byte = |digits: &str, after, radix: u32| {
        let value = u32::from_str_radix(digits, radix).ok()?;
        let byte = u8::try_from(value & 0xff).ok().filter(u8::is_ascii)?;
        Some((char::from(byte).to_string(), after))
    };
    let code = after.strip_prefix('{').filter(|_| next == 'u');
    let octal = digits(escape, 8, 3);
    let hexadecimal = digits(after, 16, 2);
    if let Some(code) = code {
        let (digits, after) = code.split_once('}')?;
        let code = char::from_u32(u32::from_str_radix(digits, 16).ok()?)?;
        Some((code.to_string(), after))
    } else if next.is_digit(8) {
        byte(octal.0, octal.1, 8)
    } else if next == 'x' && !hexadecimal.0.is_empty() {
        byte(hexadecimal.0, hexadecimal.1, 16)
    } else {
        Some(("\\".to_owned(), escape))
    }
}

/// The digits `text` starts with, `most` of them at most, and what is after
/// them.
fn digits(text: &str, radix: u32, most: usize) -> (&str, &str) {
    let digit = |(_, character): &(usize, char)| character.is_digit(radix);
    let mut after = text.char_indices().skip_while(digit);
    let end = after.next().map_or(text.len(), |(at, _)| at);
    text.split_at(end.min(most))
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
    fn a_literal_of_another_kind_is_written_as_the_file_writes_a_text() {
        let quoting = Quoting {
            double: false,
            apostrophes: true,
        };
        let heredoc = "<<<A\na\nA";
        for (new, made) in [("b", "'b'"), ("it's", "\"it's\"")] {
            assert_eq!(changed(heredoc, Quote::Heredoc, "a", new, quoting), made);
        }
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
            let Some(pieces) = read else {
                continue;
            };
            tried += 1;
            let old = pieces.said();
            let new = random.text(&said);
            let quoting = Quoting {
                double: false,
                apostrophes: false,
            };
            let made = changed(&literal, quote, &old, &new, quoting);
            assert!(!unsafe_in(&made, quote), "{literal} to {new:?} made {made}");
            let read = super::pieces(&made, quote).map(|pieces| pieces.said());
            assert_eq!(
                read.as_deref(),
                Some(new.as_str()),
                "{literal} to {new:?} made {made}"
            );
        }
    }
}
