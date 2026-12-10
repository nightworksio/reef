//! Changes to a text by the place they are at.

use std::ops::Range;

/// The changes to one text, each with the bytes it replaces.
///
/// Everything outside them stays as it is, so a format whose parser says where
/// a message is needs no printer.
#[derive(Debug, Clone, Default)]
pub struct Edits(Vec<(Range<usize>, String)>);

impl Edits {
    /// Puts `text` where `range` is. An empty range puts it between what is
    /// there, after what was put in the same place before.
    ///
    /// No two ranges may overlap.
    pub fn replace(&mut self, range: Range<usize>, text: impl Into<String>) {
        self.0.push((range, text.into()));
    }

    /// `text` with the changes made.
    #[must_use]
    pub fn apply(mut self, text: &str) -> String {
        // The sort is stable, so what is put in one place keeps its order.
        self.0.sort_by_key(|(range, _)| (range.start, range.end));
        let mut changed = String::with_capacity(text.len());
        let mut from = 0;
        for (range, new) in self.0 {
            changed.push_str(text.get(from..range.start).unwrap_or_default());
            changed.push_str(&new);
            from = range.end;
        }
        changed.push_str(text.get(from..).unwrap_or_default());
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_without_edits_is_the_same_text() {
        assert_eq!(Edits::default().apply("één\r\n"), "één\r\n");
    }

    #[test]
    fn edits_are_made_where_they_belong_in_any_order() {
        let mut edits = Edits::default();
        edits.replace(8..11, "3");
        edits.replace(4..7, "");
        edits.replace(4..4, "a");
        edits.replace(4..4, "b");
        edits.replace(11..11, "!");
        assert_eq!(edits.apply("one two six"), "one ab 3!");
    }
}
