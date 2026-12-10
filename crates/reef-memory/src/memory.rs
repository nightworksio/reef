//! The translation memory of one language pair, as an append-only file.
//!
//! A memory is kept in `.reef/memory/<source>-<target>.jsonl`, one unit per
//! line (see [`crate::line`]). Learning a translation answers the line to add
//! at the end of the file, or nothing when the memory knew it already, so the
//! file only grows and each change is one added line in a diff. The caller
//! writes it: this crate reads and writes no file, so it runs in a Worker too.
//!
//! A later line replaces an earlier one for the same source in the same place:
//! the same key, or the same translation where there is no key. Of two lines
//! for one place the later `at` wins, and of two at the same time the later
//! line, so a file that two branches added lines to, merged line by line
//! (`merge=union` in `.gitattributes`), reads the same either way.

use std::collections::HashMap;

use lunarlight_clock::Clock;
use reef_model::{Locale, Message};

use crate::error::{Errors, Mistake};
use crate::index::Index;
use crate::line;
use crate::slots::Abstracted;
use crate::unit::{Provenance, Unit};

/// What separates the texts of a message with variants in the index.
pub(crate) const BETWEEN: char = '\u{E00F}';

/// The translations from one language into another.
#[derive(Debug)]
pub struct Memory {
    source: Locale,
    target: Locale,
    /// One unit per place, in the order the first of each came.
    units: Vec<Unit>,
    /// Where each place's unit is in `units`.
    places: HashMap<String, usize>,
    /// The texts of each unit's source, read as text and slots.
    pub(crate) sources: Vec<Vec<Abstracted>>,
    pub(crate) index: Index,
}

impl Memory {
    /// A memory from `source` into `target` that knows nothing yet.
    #[must_use]
    pub fn new(source: Locale, target: Locale) -> Self {
        Self {
            source,
            target,
            units: Vec::new(),
            places: HashMap::new(),
            sources: Vec::new(),
            index: Index::default(),
        }
    }

    /// The memory the file named `file`, `text`, holds.
    ///
    /// # Errors
    ///
    /// Every line that is no unit, with what is wrong with it. A memory with
    /// a broken line is not read, because a write after it would lose it.
    pub fn read(source: Locale, target: Locale, file: &str, text: &str) -> Result<Self, Errors> {
        let mut memory = Self::new(source, target);
        let mut mistakes: Vec<Mistake> = Vec::new();
        for (index, written) in text.lines().enumerate() {
            if written.trim().is_empty() {
                continue;
            }
            match line::read(written, index + 1) {
                Ok(unit) => {
                    memory.insert(unit);
                }
                Err(mistake) => mistakes.push(mistake),
            }
        }
        if mistakes.is_empty() {
            Ok(memory)
        } else {
            Err(Errors::new(file, mistakes))
        }
    }

    /// The language translated from.
    #[must_use]
    pub fn source(&self) -> &Locale {
        &self.source
    }

    /// The language translated into.
    #[must_use]
    pub fn target(&self) -> &Locale {
        &self.target
    }

    /// The name of its file in `.reef/memory/`: `en-nl.jsonl`.
    #[must_use]
    pub fn file_name(&self) -> String {
        format!("{}-{}.jsonl", self.source, self.target)
    }

    /// What it knows, one unit per place, in the order each was first learned.
    #[must_use]
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// Remembers that `source` is translated as `target`, now. The target is
    /// taken to be written in the source's syntax.
    ///
    /// Answers the line to add to the file, or `None` when the memory knew it.
    pub fn learn(
        &mut self,
        source: Message,
        mut target: Message,
        provenance: Provenance,
        clock: &impl Clock,
    ) -> Option<String> {
        target.syntax = source.syntax;
        self.insert(Unit {
            source,
            target,
            key: provenance.key,
            note: provenance.note,
            origin: provenance.origin,
            state: provenance.state,
            at: crate::unit::now(clock),
        })
    }

    /// Remembers `unit`, as it says.
    ///
    /// Answers the line to add to the file, or `None` when the memory knew
    /// it, or knew something later for its place.
    pub fn insert(&mut self, unit: Unit) -> Option<String> {
        let identity = unit.identity();
        if let Some(known) = self
            .places
            .get(&identity)
            .and_then(|at| self.units.get_mut(*at))
        {
            if unit.at < known.at || known.same(&unit) {
                return None;
            }
            *known = unit;
            return Some(line::write(known));
        }
        let texts: Vec<Abstracted> = unit
            .source
            .variants
            .iter()
            .map(|variant| Abstracted::of(&variant.text, unit.source.syntax))
            .collect();
        self.index.add(&joined(&texts));
        self.sources.push(texts);
        self.places.insert(identity, self.units.len());
        let written = line::write(&unit);
        self.units.push(unit);
        Some(written)
    }

    /// The whole file, as it is after a fresh start: one line per place, in
    /// the order of their sources, so two memories that know the same are
    /// the same bytes.
    #[must_use]
    pub fn compacted(&self) -> String {
        self.sorted()
            .into_iter()
            .map(|unit| line::write(unit) + "\n")
            .collect()
    }

    /// Its units in the order of their places, which is that of their sources.
    pub(crate) fn sorted(&self) -> Vec<&Unit> {
        let mut units: Vec<(String, &Unit)> = self
            .units
            .iter()
            .map(|unit| (unit.identity(), unit))
            .collect();
        units.sort_by(|(left, _), (right, _)| left.cmp(right));
        units.into_iter().map(|(_, unit)| unit).collect()
    }
}

/// The normal forms of the texts of one message, as one.
pub(crate) fn joined(texts: &[Abstracted]) -> Vec<char> {
    let mut joined = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            joined.push(BETWEEN);
        }
        joined.extend(text.normal());
    }
    joined
}

#[cfg(test)]
mod tests;
