//! Finding a word or a phrase in a text, as a whole.

use std::ops::Range;

use serde::Deserialize;

/// Whether case matters when a term is looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Case {
    /// `Invoice` is found for `invoice`. The preset.
    #[default]
    Insensitive,
    /// Only as it is written: `Sie` is not `sie`.
    Sensitive,
}

/// Where `needle` is in `text`, as a whole: not as part of a longer word.
/// Nothing is found for an empty needle.
pub(crate) fn find(text: &str, needle: &str, case: Case) -> Vec<Range<usize>> {
    let same = |a: char, b: char| match case {
        Case::Sensitive => a == b,
        Case::Insensitive => a == b || a.to_lowercase().eq(b.to_lowercase()),
    };
    let edge = |character: Option<char>| !character.is_some_and(char::is_alphanumeric);
    let mut found = Vec::new();
    let mut next = 0;
    for (start, _) in text.char_indices() {
        if start < next
            || !edge(
                text.get(..start)
                    .and_then(|before| before.chars().next_back()),
            )
        {
            continue;
        }
        let rest = text.get(start..).unwrap_or_default();
        let mut characters = rest.char_indices();
        let matched = needle.chars().all(|wanted| {
            characters
                .next()
                .is_some_and(|(_, character)| same(character, wanted))
        });
        let end = start + characters.next().map_or(rest.len(), |(at, _)| at);
        if matched
            && !needle.is_empty()
            && edge(text.get(end..).and_then(|after| after.chars().next()))
        {
            found.push(start..end);
            next = end;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: usize, end: usize) -> Range<usize> {
        Range { start, end }
    }

    #[test]
    fn a_word_is_found_whole_and_not_inside_another() {
        let text = "Invoice, invoices and the invoice.";
        assert_eq!(find(text, "invoice", Case::Insensitive), [0..7, 26..33]);
        assert_eq!(find(text, "invoice", Case::Sensitive), [at(26, 33)]);
        assert_eq!(
            find("Pay the Reef invoice", "reef invoice", Case::Insensitive),
            [at(8, 20)]
        );
        assert_eq!(
            find("abc", "", Case::Insensitive),
            Vec::<Range<usize>>::new()
        );
        assert_eq!(
            find("ab", "abc", Case::Insensitive),
            Vec::<Range<usize>>::new()
        );
    }

    #[test]
    fn letters_past_ascii_are_compared_by_their_case_too() {
        assert_eq!(
            find("Über ÜBER über", "über", Case::Insensitive),
            [0..5, 6..11, 12..17]
        );
        assert_eq!(find("Ви або ви", "Ви", Case::Sensitive), [at(0, 4)]);
    }
}
