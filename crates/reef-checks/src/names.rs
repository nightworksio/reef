//! The names a project's own translations keep: the app's, a bank's, a
//! product's.
//!
//! Nothing in `Beatrax` alone says that it is a name and `Settings` is not.
//! The catalogs do: a sentence with the one has it in every language, and a
//! sentence with the other has it in English alone.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use reef_model::{Entry, Key};

use crate::project::{Project, keys};

/// The most words of a name.
const WORDS: usize = 3;

/// The fewest translations that have to keep a name.
const FEWEST: usize = 3;

/// How many have to keep it for each that does not: a sentence may say it
/// another way, as "the app".
const FOR_ONE: usize = 9;

/// Those of `texts` that the translations of the messages they are in keep as
/// they are. A text no message has is none of them.
pub(crate) fn kept<'t>(project: &Project, texts: &BTreeSet<&'t str>) -> BTreeSet<&'t str> {
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let sources = project.sources.iter();
    let named: Vec<BTreeMap<&Key, BTreeSet<&'t str>>> = sources
        .map(|source| {
            let entries = keys(&source.catalog);
            let named = entries.map(|entry| (&entry.key, inside(entry, texts)));
            named.filter(|(_, names)| !names.is_empty()).collect()
        })
        .collect();
    for target in &project.targets {
        let Some(named) = named.get(target.source) else {
            continue;
        };
        for entry in keys(&target.catalog) {
            for name in named.get(&entry.key).into_iter().flatten() {
                let variants = &entry.message.variants;
                let (with, without) = counts.entry(name).or_default();
                if variants.iter().any(|variant| variant.text.contains(name)) {
                    *with += 1;
                } else {
                    *without += 1;
                }
            }
        }
    }
    let kept = counts
        .into_iter()
        .filter(|(_, (with, without))| *with >= FEWEST && *with >= without.saturating_mul(FOR_ONE));
    kept.map(|(name, _)| name).collect()
}

/// Those of `names` that a text of `entry` has, as whole words.
fn inside<'t>(entry: &Entry, names: &BTreeSet<&'t str>) -> BTreeSet<&'t str> {
    let mut found = BTreeSet::new();
    for variant in &entry.message.variants {
        let words = words(&variant.text);
        for (at, first) in words.iter().enumerate() {
            for last in words.iter().skip(at).take(WORDS) {
                let part = variant.text.get(first.start..last.end);
                found.extend(part.and_then(|part| names.get(part)));
            }
        }
    }
    found
}

/// Where each word of `text` is: a run of letters and digits.
fn words(text: &str) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    for (at, character) in text.char_indices() {
        if character.is_alphanumeric() {
            let end = at + character.len_utf8();
            match words.last_mut() {
                Some(word) if word.end == at => word.end = end,
                _ => words.push(at..end),
            }
        }
    }
    words
}

#[cfg(test)]
pub(crate) mod tests;
