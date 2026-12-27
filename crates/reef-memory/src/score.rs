//! How alike two texts are, and why.
//!
//! Two texts are compared by their skeletons in normal form (see
//! [`Abstracted::normal`]): the Levenshtein distance in characters, as a share
//! of the longer one, rounded down to a percentage. What the skeletons hide
//! then costs a point each: placeholders, tags or numbers that are written
//! otherwise, and case or spacing. So 100% is the same text, and a text that
//! differs in a placeholder alone is 99%.

use std::fmt::{self, Write};

use crate::slots::{Abstracted, SlotKind};

/// How alike a query and a remembered source are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    /// The score, from 0 to 100.
    pub percent: u8,
    /// How many characters were inserted, removed or replaced to make one
    /// skeleton the other.
    pub edits: usize,
    /// How many characters the longer skeleton has.
    pub length: usize,
    /// What the skeletons hide that differs, a point each.
    pub penalties: Vec<Penalty>,
}

/// Something that differs where the skeletons do not show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Penalty {
    /// Placeholders are named otherwise. A suggestion has the query's.
    Placeholders,
    /// Tags are written otherwise. A suggestion has the query's.
    Markup,
    /// Numbers differ. A suggestion has the query's, where it had the same.
    Numbers,
    /// Letters are in another case, or white space is otherwise.
    Written,
}

impl Penalty {
    /// What it costs.
    #[must_use]
    pub const fn points(self) -> u8 {
        1
    }

    /// What it says, for a person.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Placeholders => "placeholders differ",
            Self::Markup => "markup differs",
            Self::Numbers => "numbers differ",
            Self::Written => "case or spacing differs",
        }
    }
}

impl Score {
    /// How alike two texts are, whatever they are texts of.
    #[must_use]
    pub fn between(one: &Abstracted, other: &Abstracted) -> Self {
        Self::of(&[(one, other)])
    }

    /// The score of a query against a source, compared text by text: each
    /// pair is a text of the query and the source's text with the same
    /// conditions.
    pub(crate) fn of(pairs: &[(&Abstracted, &Abstracted)]) -> Self {
        let mut edits = 0;
        let mut length = 0;
        let mut penalties = Vec::new();
        for (query, source) in pairs {
            let (left, right) = (query.normal(), source.normal());
            let apart = distance(&left, &right);
            edits += apart;
            length += left.len().max(right.len());
            for penalty in differences(query, source, apart) {
                if !penalties.contains(&penalty) {
                    penalties.push(penalty);
                }
            }
        }
        penalties.sort_unstable();
        let alike = ((length - edits) * 100).checked_div(length).unwrap_or(100);
        let points: usize = penalties
            .iter()
            .map(|penalty| usize::from(penalty.points()))
            .sum();
        let percent = u8::try_from(alike.saturating_sub(points)).unwrap_or(100);
        Self {
            percent,
            edits,
            length,
            penalties,
        }
    }
}

impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plural = |count: usize, one: &'static str, many: &'static str| {
            if count == 1 { one } else { many }
        };
        let mut text = format!(
            "{}%: {} {} in {} {}",
            self.percent,
            self.edits,
            plural(self.edits, "edit", "edits"),
            self.length,
            plural(self.length, "character", "characters"),
        );
        for penalty in &self.penalties {
            let _ = write!(text, ", {} (-{})", penalty.describe(), penalty.points());
        }
        f.write_str(&text)
    }
}

/// What differs between two texts that their skeletons hide.
fn differences(query: &Abstracted, source: &Abstracted, edits: usize) -> Vec<Penalty> {
    if query.text() == source.text() {
        return Vec::new();
    }
    let written = |text: &Abstracted, kinds: &[SlotKind]| -> Vec<String> {
        let slots = text.slots().iter().enumerate();
        slots
            .filter(|(_, slot)| kinds.contains(&slot.kind))
            .map(|(index, _)| text.written(index).to_owned())
            .collect()
    };
    let checks = [
        (Penalty::Placeholders, &[SlotKind::Placeholder][..]),
        (
            Penalty::Markup,
            &[SlotKind::Open, SlotKind::Close, SlotKind::Standalone][..],
        ),
        (Penalty::Numbers, &[SlotKind::Number][..]),
    ];
    let mut penalties: Vec<Penalty> = checks
        .into_iter()
        .filter(|(_, kinds)| written(query, kinds) != written(source, kinds))
        .map(|(penalty, _)| penalty)
        .collect();
    if edits == 0 && query.skeleton() != source.skeleton() {
        penalties.push(Penalty::Written);
    }
    penalties
}

/// The Levenshtein distance between `left` and `right`, in characters.
pub(crate) fn distance(left: &[char], right: &[char]) -> usize {
    // One row of the table, overwritten in place: before a cell is written it
    // holds the value above it.
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, a) in left.iter().enumerate() {
        let mut diagonal = i;
        let mut before = i + 1;
        if let Some(first) = row.first_mut() {
            *first = before;
        }
        for (b, cell) in right.iter().zip(row.iter_mut().skip(1)) {
            let above = *cell;
            let value = (diagonal + usize::from(a != b))
                .min(before + 1)
                .min(above + 1);
            diagonal = above;
            before = value;
            *cell = value;
        }
    }
    row.last().copied().unwrap_or_default()
}

#[cfg(test)]
mod tests;
