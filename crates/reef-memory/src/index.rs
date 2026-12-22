//! Which remembered sources are worth comparing with a query.
//!
//! The Levenshtein distance costs the product of two lengths, so it is not
//! worked out for every unit. Each source is indexed by its trigrams, the
//! runs of three characters of its normal form, and a query is compared with
//! the sources that share the most trigrams with it and whose length leaves
//! the score it asks for within reach.

use std::collections::HashMap;

/// What a text is padded with, so that its first and last characters, and a
/// text shorter than three, have trigrams too.
const START: char = '\u{2}';
const END: char = '\u{3}';

/// The trigrams of every indexed source.
#[derive(Debug, Default)]
pub(crate) struct Index {
    /// Each trigram, and the sources that have it, in the order they came.
    grams: HashMap<[char; 3], Vec<usize>>,
    /// The length of each source.
    lengths: Vec<usize>,
}

impl Index {
    /// Indexes `normal` as the next source.
    pub(crate) fn add(&mut self, normal: &[char]) {
        let id = self.lengths.len();
        for gram in grams(normal) {
            self.grams.entry(gram).or_default().push(id);
        }
        self.lengths.push(normal.len());
    }

    /// At most `limit` sources to compare with `normal`, most alike first:
    /// those that share a trigram with it, and whose length allows a score
    /// of `minimum`.
    pub(crate) fn candidates(&self, normal: &[char], minimum: u8, limit: usize) -> Vec<usize> {
        let mut shared: HashMap<usize, usize> = HashMap::new();
        for gram in grams(normal) {
            for id in self.grams.get(&gram).into_iter().flatten() {
                *shared.entry(*id).or_default() += 1;
            }
        }
        let reachable = |id: &usize| {
            let length = self.lengths.get(*id).copied().unwrap_or_default();
            let (short, long) = (length.min(normal.len()), length.max(normal.len()));
            long == 0 || short * 100 / long >= usize::from(minimum)
        };
        let mut found: Vec<(usize, usize)> =
            shared.into_iter().filter(|(id, _)| reachable(id)).collect();
        found.sort_unstable_by(|(id, count), (other, more)| more.cmp(count).then(id.cmp(other)));
        found.truncate(limit);
        found.into_iter().map(|(id, _)| id).collect()
    }
}

/// The trigrams of `normal`, each once.
fn grams(normal: &[char]) -> Vec<[char; 3]> {
    let padded: Vec<char> = [START, START]
        .into_iter()
        .chain(normal.iter().copied())
        .chain([END, END])
        .collect();
    let mut grams: Vec<[char; 3]> = padded
        .windows(3)
        .filter_map(|window| <[char; 3]>::try_from(window).ok())
        .collect();
    grams.sort_unstable();
    grams.dedup();
    grams
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn an_empty_text_has_trigrams_too() {
        assert_eq!(grams(&[]), [[START, START, END], [START, END, END]]);
        assert_eq!(grams(&chars("aaaa")).len(), 5);
    }

    #[test]
    fn the_sources_that_share_most_come_first() {
        let mut index = Index::default();
        for text in ["open the file", "close the file", "delete everything"] {
            index.add(&chars(text));
        }
        assert_eq!(index.candidates(&chars("open the file"), 0, 10), [0, 1]);
        assert_eq!(index.candidates(&chars("open the file"), 0, 1), [0]);
        assert_eq!(
            index.candidates(&chars("delete every file"), 0, 1),
            [2],
            "the most alike, and not the first"
        );
        assert_eq!(index.candidates(&chars("zzz"), 0, 10), Vec::<usize>::new());
    }

    #[test]
    fn a_source_too_long_or_short_for_the_score_asked_is_left_out() {
        let mut index = Index::default();
        index.add(&chars("open"));
        index.add(&chars("open the file now"));
        index.add(&[]);
        assert_eq!(index.candidates(&chars("open"), 70, 10), [0]);
        assert_eq!(index.candidates(&chars("open"), 20, 10), [0, 1]);
        assert_eq!(index.candidates(&[], 100, 10), [2]);
    }
}
