//! What is wrong with a file a project wrote, where, and what to do instead:
//! one shape, so that `reef doctor` reports a broken memory, a glossary and
//! `reef.toml` alike.

use std::fmt;

use lunarlight_lines::{Ends, Lines, Unit};

/// One mistake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// The line, counted from one.
    pub line: u32,
    /// The column, counted from one, in characters.
    pub column: u32,
    /// What is wrong.
    pub what: String,
    /// What to do about it.
    pub fix: String,
}

impl Mistake {
    /// A mistake at the byte `offset` of `text`. One within a character is at
    /// the character, and one past the end is at the end.
    #[must_use]
    pub fn at(text: &str, offset: usize, what: impl Into<String>, fix: impl Into<String>) -> Self {
        let lines = Lines::with_ends(text, Ends::Newline);
        let place = lines.position(text.floor_char_boundary(offset), Unit::Char);
        let (line, column) = place.map_or((1, 1), |place| (place.line, place.column));
        Self {
            line: u32::try_from(line).unwrap_or(u32::MAX),
            column: u32::try_from(column).unwrap_or(u32::MAX),
            what: what.into(),
            fix: fix.into(),
        }
    }
}

/// Every mistake found in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Errors {
    /// The file, as it was named.
    pub file: String,
    /// The mistakes, in the order the file has them.
    pub mistakes: Vec<Mistake>,
}

impl Errors {
    /// `mistakes`, found in `file`, in its order.
    #[must_use]
    pub fn new(file: &str, mut mistakes: Vec<Mistake>) -> Self {
        mistakes.sort_by_key(|mistake| (mistake.line, mistake.column));
        Self {
            file: file.to_owned(),
            mistakes,
        }
    }
}

impl fmt::Display for Errors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, mistake) in self.mistakes.iter().enumerate() {
            let Mistake {
                line,
                column,
                what,
                fix,
            } = mistake;
            let separator = if at == 0 { "" } else { "\n" };
            write!(f, "{separator}{}:{line}:{column}: {what}; {fix}", self.file)?;
        }
        Ok(())
    }
}

impl std::error::Error for Errors {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_its_line_and_its_column_in_characters() {
        let text = "one\nzwei ö x";
        let mistake = Mistake::at(text, text.len() - 1, "what", "fix");
        assert_eq!((mistake.line, mistake.column), (2, 8));
        let first = Mistake::at(text, 0, "what", "fix");
        assert_eq!((first.line, first.column), (1, 1));
        let within = Mistake::at(text, text.len() - 2, "what", "fix");
        assert_eq!((within.line, within.column), (2, 7));
        let past = Mistake::at(text, text.len() + 9, "what", "fix");
        assert_eq!((past.line, past.column), (2, 9));
        let inside = Mistake::at("é", 1, "what", "fix");
        assert_eq!((inside.line, inside.column), (1, 1));
    }

    #[test]
    fn the_mistakes_are_told_in_the_order_of_the_file() {
        let late = Mistake::at("a\nb", 2, "late", "fix it");
        let early = Mistake::at("a\nb", 0, "early", "fix that");
        let errors = Errors::new("memory.jsonl", vec![late, early]);
        assert_eq!(
            errors.to_string(),
            "memory.jsonl:1:1: early; fix that\nmemory.jsonl:2:1: late; fix it"
        );
    }
}
