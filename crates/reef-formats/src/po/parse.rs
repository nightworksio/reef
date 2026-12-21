//! A PO file, as the lines it is written in.

use std::ops::Range;

use crate::Error;
use crate::pieces::{Piece, Pieces};

/// A PO file: its entries, each with where it is.
#[derive(Debug)]
pub(super) struct Po {
    /// Every entry, in the file's order, with comments that stand alone and
    /// obsolete entries among them.
    pub(super) units: Vec<Unit>,
}

/// One entry, or comments that stand alone between two.
#[derive(Debug, Default)]
pub(super) struct Unit {
    /// From the start of its first line to the end of its last, without the
    /// line's end.
    pub(super) at: Range<usize>,
    /// Its comments, in order.
    pub(super) comments: Vec<Comment>,
    pub(super) context: Option<Str>,
    pub(super) id: Option<Str>,
    pub(super) plural: Option<Str>,
    /// Its `msgstr`, or each `msgstr[n]` in turn.
    pub(super) strs: Vec<Str>,
    /// Whether it is kept as `#~` lines, which gettext no longer uses.
    pub(super) obsolete: bool,
}

/// One comment line.
#[derive(Debug, Clone)]
pub(super) struct Comment {
    /// What follows the `#`: ` ` for a translator's, `.` for the code's, `:`
    /// for a reference, `,` for flags and `|` for a previous text.
    pub(super) kind: char,
    /// The line, with its end.
    pub(super) line: Range<usize>,
    /// What it says, without its mark and the space after it.
    pub(super) text: String,
}

/// A keyword and its string, which may go on over several lines.
#[derive(Debug)]
pub(super) struct Str {
    /// From the first line of the keyword to the end of its last string,
    /// without the line's end.
    pub(super) at: Range<usize>,
    /// Within the quotes of each of its strings.
    pub(super) strings: Vec<Range<usize>>,
    /// What it says.
    pub(super) value: String,
}

impl Unit {
    /// The comment lines of one kind.
    pub(super) fn comments(&self, kind: char) -> impl Iterator<Item = &Comment> {
        self.comments
            .iter()
            .filter(move |comment| comment.kind == kind)
    }

    /// Whether it is the header, which says how the file is written.
    pub(super) fn is_header(&self) -> bool {
        !self.obsolete
            && self.context.is_none()
            && self.id.as_ref().is_some_and(|id| id.value.is_empty())
    }
}

impl Str {
    /// Its text, as the pieces it is written in.
    pub(super) fn pieces(&self, text: &str) -> Pieces {
        let mut pieces = Vec::new();
        for string in &self.strings {
            let mut rest = text.get(string.clone()).unwrap_or_default();
            while let Some((length, decoded)) = unescape(rest) {
                let at = string.end - rest.len();
                if let Decoded::Char(char) = decoded {
                    pieces.push(Piece {
                        at: at..at + length,
                        text: char.to_string(),
                        place: 0,
                    });
                }
                rest = rest.get(length..).unwrap_or_default();
            }
        }
        Pieces {
            pieces,
            empty: self
                .strings
                .first()
                .map_or(self.at.end, |string| string.start),
        }
    }
}

impl Po {
    /// The entries of `text`.
    pub(super) fn parse(text: &str) -> Result<Self, Error> {
        let mut reader = Reader {
            text,
            units: Vec::new(),
            unit: Unit::default(),
        };
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            let content = line.trim_end_matches(['\n', '\r']);
            reader.line(start..start + content.len(), start + line.len())?;
            start += line.len();
        }
        reader.close()?;
        Ok(Self {
            units: reader.units,
        })
    }
}

/// What has been read of a file.
struct Reader<'t> {
    text: &'t str,
    units: Vec<Unit>,
    /// The unit being read.
    unit: Unit,
}

impl Reader<'_> {
    /// Reads the line at `at`, whose end is before `end`.
    fn line(&mut self, at: Range<usize>, end: usize) -> Result<(), Error> {
        let content = self.text.get(at.clone()).unwrap_or_default();
        let trimmed = content.trim_start();
        let start = at.start + content.len() - trimmed.len();
        let wrong = |what: &str| Error::at(self.text, at.start, what);
        if trimmed.trim_end().is_empty() {
            return self.close();
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            let obsolete = rest.starts_with('~');
            if self.started() || self.unit.obsolete && !obsolete {
                self.close()?;
            }
            self.extend(&at);
            if obsolete {
                self.unit.obsolete = true;
            } else {
                self.unit.comments.push(comment(rest, at.start..end));
            }
            return Ok(());
        }
        if self.unit.obsolete {
            self.close()?;
        }
        if trimmed.starts_with('"') {
            let (inside, value) = string(self.text, start, at.end)?;
            let unit = &mut self.unit;
            let last = unit.strs.last_mut().or(unit.plural.as_mut());
            let last = last
                .or(unit.id.as_mut())
                .or(unit.context.as_mut())
                .ok_or_else(|| wrong("a string follows no keyword"))?;
            last.strings.push(inside);
            last.value.push_str(&value);
            last.at.end = at.end;
            unit.at.end = at.end;
            return Ok(());
        }
        let keyword = trimmed.split([' ', '\t', '"']).next().unwrap_or_default();
        let after = trimmed.get(keyword.len()..).unwrap_or_default();
        let quote = start + keyword.len() + after.len() - after.trim_start().len();
        let (inside, value) = string(self.text, quote, at.end)?;
        let str = Str {
            at: start..at.end,
            strings: vec![inside],
            value,
        };
        let unit = &self.unit;
        match keyword {
            "msgctxt" if self.started() => self.close()?,
            "msgid" if unit.id.is_some() => self.close()?,
            "msgid_plural"
                if unit.id.is_some() && unit.plural.is_none() && unit.strs.is_empty() => {}
            "msgctxt" | "msgid" => {}
            _ if unit.id.is_some() && Some(keyword) == expected(unit).as_deref() => {}
            _ => return Err(wrong(&format!("`{keyword}` is not where it can be"))),
        }
        self.extend(&at);
        let unit = &mut self.unit;
        match keyword {
            "msgctxt" => unit.context = Some(str),
            "msgid" => unit.id = Some(str),
            "msgid_plural" => unit.plural = Some(str),
            _ => unit.strs.push(str),
        }
        Ok(())
    }

    /// Whether the unit being read has a keyword.
    fn started(&self) -> bool {
        self.unit.id.is_some() || self.unit.context.is_some()
    }

    /// Takes the line at `at` into the unit being read.
    fn extend(&mut self, at: &Range<usize>) {
        let unit = &mut self.unit;
        if unit.comments.is_empty() && !unit.obsolete && unit.context.is_none() && unit.id.is_none()
        {
            unit.at.start = at.start;
        }
        unit.at.end = at.end;
    }

    /// Ends the unit being read.
    fn close(&mut self) -> Result<(), Error> {
        let unit = std::mem::take(&mut self.unit);
        let wrong = |what: &str| Err(Error::at(self.text, unit.at.start, what));
        if unit.context.is_some() && unit.id.is_none() {
            return wrong("a `msgctxt` has no `msgid`");
        }
        if unit.id.is_some() && unit.strs.is_empty() {
            return wrong("a `msgid` has no `msgstr`");
        }
        if !unit.comments.is_empty() || unit.obsolete || unit.id.is_some() {
            self.units.push(unit);
        }
        Ok(())
    }
}

/// The keyword the next `msgstr` of `unit` is written with, if it has another.
fn expected(unit: &Unit) -> Option<String> {
    if unit.plural.is_some() {
        Some(format!("msgstr[{}]", unit.strs.len()))
    } else {
        unit.strs.is_empty().then(|| "msgstr".to_owned())
    }
}

/// The comment `#` and then `rest`, on the line at `line`.
fn comment(rest: &str, line: Range<usize>) -> Comment {
    let (kind, said) = match rest.chars().next() {
        Some(kind @ ('.' | ':' | ',' | '|')) => (kind, rest.get(1..).unwrap_or_default()),
        _ => (' ', rest),
    };
    Comment {
        kind,
        line,
        text: said.strip_prefix(' ').unwrap_or(said).to_owned(),
    }
}

/// The string whose `"` is at `quote` in `text`, on a line that ends at
/// `end`: within its quotes, and what it says.
fn string(text: &str, quote: usize, end: usize) -> Result<(Range<usize>, String), Error> {
    let wrong = |what: &str| Error::at(text, quote, what);
    let mut rest = text
        .get(quote..end)
        .and_then(|line| line.strip_prefix('"'))
        .ok_or_else(|| wrong("a keyword has no string"))?;
    let mut value = String::new();
    let after = loop {
        if let Some(after) = rest.strip_prefix('"') {
            break after;
        }
        let (length, decoded) = unescape(rest).ok_or_else(|| wrong("a string has no end"))?;
        let Decoded::Char(char) = decoded else {
            return Err(wrong("a string has an escape gettext does not know"));
        };
        value.push(char);
        rest = rest.get(length..).unwrap_or_default();
    };
    if !after.trim().is_empty() {
        return Err(wrong("there is more after a string"));
    }
    Ok((quote + 1..end - after.len() - 1, value))
}

/// One character of a string, as it is written and what it says.
#[derive(Debug, PartialEq, Eq)]
enum Decoded {
    Char(char),
    Wrong,
}

/// The first character of `text`, inside a string: how long it is written, and
/// what it says. None at a closing `"` or at the end. Of an escape that is
/// none, the length is that of its backslash.
fn unescape(text: &str) -> Option<(usize, Decoded)> {
    let mut chars = text.chars();
    let first = chars.next().filter(|first| *first != '"')?;
    if first != '\\' {
        return Some((first.len_utf8(), Decoded::Char(first)));
    }
    let Some(escaped) = chars.next() else {
        return Some((1, Decoded::Wrong));
    };
    let simple = match escaped {
        'n' => Some('\n'),
        't' => Some('\t'),
        'r' => Some('\r'),
        'a' => Some('\u{7}'),
        'b' => Some('\u{8}'),
        'f' => Some('\u{c}'),
        'v' => Some('\u{b}'),
        '\\' | '"' | '\'' | '?' => Some(escaped),
        _ => None,
    };
    if let Some(char) = simple {
        return Some((2, Decoded::Char(char)));
    }
    let (radix, digits, skip) = match escaped {
        '0'..='7' => (8, 3, 1),
        'x' => (16, 2, 2),
        _ => return Some((1, Decoded::Wrong)),
    };
    let number: String = text
        .chars()
        .skip(skip)
        .take(digits)
        .take_while(|digit| digit.is_digit(radix))
        .collect();
    let length = skip + number.len();
    // A byte above ASCII would be half a character of UTF-8.
    let char = u8::from_str_radix(&number, radix)
        .ok()
        .filter(u8::is_ascii)
        .map_or(Decoded::Wrong, |byte| Decoded::Char(char::from(byte)));
    Some((length, char))
}

/// `text` as a PO string writes it, without its quotes.
pub(super) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for char in text.chars() {
        match char {
            '\n' => escaped.push_str("\\n"),
            '\t' => escaped.push_str("\\t"),
            '\r' => escaped.push_str("\\r"),
            '\u{7}' => escaped.push_str("\\a"),
            '\u{8}' => escaped.push_str("\\b"),
            '\u{c}' => escaped.push_str("\\f"),
            '\u{b}' => escaped.push_str("\\v"),
            '\\' | '"' => {
                escaped.push('\\');
                escaped.push(char);
            }
            _ => escaped.push(char),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_escape_gettext_knows_is_read() {
        let text = r#""\n\t\r\a\b\f\v\\\"\'\?\101\x42\7""#;
        let (_, value) = string(text, 0, text.len()).expect("it is a string");
        assert_eq!(value, "\n\t\r\u{7}\u{8}\u{c}\u{b}\\\"'?AB\u{7}");
        assert_eq!(escape(&value), r#"\n\t\r\a\b\f\v\\\"'?AB\a"#);
        // Where it is within its quotes, whatever space is after them.
        let spaced = "msgid \"a\"  ";
        assert_eq!(
            string(spaced, 6, spaced.len()).expect("it is a string"),
            (7..8, "a".to_owned())
        );
    }

    #[test]
    fn a_wrong_escape_is_an_error() {
        for wrong in [
            r#""\q""#,
            r#""\xff""#,
            r#""\377""#,
            r#""\x""#,
            "\"\\",
            "\"a",
            r#""a" b"#,
        ] {
            assert!(string(wrong, 0, wrong.len()).is_err(), "{wrong}");
        }
    }
}
