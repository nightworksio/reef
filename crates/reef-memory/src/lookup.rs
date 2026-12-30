//! Suggestions from a memory for a message.
//!
//! A query is read as text and slots (see [`crate::slots`]), the index names
//! the sources worth comparing, and each is scored (see [`crate::score`]). A
//! source with variants is compared with a query that has the same: each text
//! with the one for the same conditions. A suggestion is the remembered
//! translation with each slot the source shared with the query written as the
//! query writes it, so `Hello :user` gets `Hallo :user` from a memory that
//! knew `Hello :name` as `Hallo :name`.

use lunarlight_messageformat::PluralRules;
use reef_model::{Key, Message, Variant, When};

use crate::memory::{Memory, joined};
use crate::score::Score;
use crate::slots::{Abstracted, SlotKind};
use crate::unit::Unit;

/// How a memory is asked. The default is the preset: the three best
/// suggestions of 70% or more, from the fifty sources most alike by trigrams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lookup {
    /// The lowest score a suggestion may have.
    pub minimum: u8,
    /// The most suggestions.
    pub limit: usize,
    /// How many sources are scored.
    pub candidates: usize,
}

impl Default for Lookup {
    fn default() -> Self {
        Self {
            minimum: 70,
            limit: 3,
            candidates: 50,
        }
    }
}

/// A translation the memory suggests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion<'m> {
    /// The unit it comes from.
    pub unit: &'m Unit,
    /// How alike the unit's source and the query are, and why.
    pub score: Score,
    /// The unit's translation, with the query's placeholders, markup and
    /// numbers where the source had its own.
    pub text: Message,
    /// What a translator should look at before taking it.
    pub notes: Vec<Note>,
}

/// Something a suggestion may have wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// The translation has a placeholder the query has none for, which is
    /// left as it was.
    Kept(String),
    /// The query has a placeholder the translation has nowhere.
    Missing(String),
    /// The translation lacks plural categories the target language has.
    Plurals(Vec<&'static str>),
}

impl Memory {
    /// The best translations it knows for `query`, best first.
    #[must_use]
    pub fn lookup(&self, query: &Message, options: &Lookup) -> Vec<Suggestion<'_>> {
        let mut found = self.scored(query, options.minimum, options.candidates);
        let mut seen: Vec<Message> = Vec::new();
        found.retain(|suggestion| {
            let new = !seen.contains(&suggestion.text);
            seen.push(suggestion.text.clone());
            new
        });
        found.truncate(options.limit);
        found
    }

    /// The translation it knows for exactly `query`, as the message `key`: the
    /// one it has for that key, or else the one that every other message with
    /// that source has. None where those differ, as one source may be a title
    /// here and a button there, and nothing says which this is; and none that
    /// has something to look at first.
    #[must_use]
    pub fn exact(&self, query: &Message, key: &Key) -> Option<Suggestion<'_>> {
        let mut found = self.scored(query, 100, usize::MAX);
        let own = |found: &Suggestion<'_>| found.unit.key.as_ref() == Some(key);
        let one = if let Some(at) = found.iter().position(own) {
            found.swap_remove(at)
        } else {
            let mut found = found.into_iter();
            let one = found.next()?;
            found.all(|other| other.text == one.text).then_some(one)?
        };
        one.notes.is_empty().then_some(one)
    }

    /// The translation of each of the `candidates` sources most alike that
    /// scores `minimum` or more, best first.
    fn scored(&self, query: &Message, minimum: u8, candidates: usize) -> Vec<Suggestion<'_>> {
        let asked: Vec<Abstracted> = query
            .variants
            .iter()
            .map(|variant| Abstracted::of(&variant.text, query.syntax))
            .collect();
        let candidates = self.index.candidates(&joined(&asked), minimum, candidates);
        let mut found: Vec<Suggestion<'_>> = Vec::new();
        let known = candidates
            .into_iter()
            .filter_map(|id| Some((self.units().get(id)?, self.sources.get(id)?)));
        for (unit, sources) in known {
            let Some(pairs) = paired(query, &asked, &unit.source, sources) else {
                continue;
            };
            let score = Score::of(&pairs);
            if score.percent >= minimum {
                let (text, notes) = suggested(&pairs, unit, self);
                found.push(Suggestion {
                    unit,
                    score,
                    text,
                    notes,
                });
            }
        }
        found.sort_by(|one, other| {
            let percent = other.score.percent.cmp(&one.score.percent);
            let origin = one.unit.origin.rank().cmp(&other.unit.origin.rank());
            percent.then(origin).then(other.unit.at.cmp(&one.unit.at))
        });
        found
    }
}

/// Each text of the query with the source's text for the same conditions, or
/// `None` when the two have other variants or another syntax.
fn paired<'a>(
    query: &Message,
    asked: &'a [Abstracted],
    source: &Message,
    sources: &'a [Abstracted],
) -> Option<Vec<(&'a Abstracted, &'a Abstracted)>> {
    if query.syntax != source.syntax || query.variants.len() != source.variants.len() {
        return None;
    }
    let texts = query.variants.iter().zip(asked);
    texts
        .map(|(variant, text)| {
            let at = source
                .variants
                .iter()
                .position(|other| other.when == variant.when)?;
            Some((text, sources.get(at)?))
        })
        .collect()
}

/// For each slot of `source`, the slot of `query` that stands in its place:
/// first one of its kind written the same, then the next one of its kind.
fn partners(source: &Abstracted, query: &Abstracted) -> Vec<Option<usize>> {
    let mut taken = vec![false; query.slots().len()];
    let mut partners: Vec<Option<usize>> = vec![None; source.slots().len()];
    for same in [true, false] {
        for (index, (slot, partner)) in source.slots().iter().zip(partners.iter_mut()).enumerate() {
            if partner.is_some() {
                continue;
            }
            let free = query.slots().iter().zip(taken.iter_mut()).enumerate();
            let found = free.into_iter().find(|(at, (other, taken))| {
                !**taken
                    && other.kind == slot.kind
                    && (!same || query.written(*at) == source.written(index))
            });
            if let Some((at, (_, taken))) = found {
                *taken = true;
                *partner = Some(at);
            }
        }
    }
    partners
}

/// The unit's translation with the query's slots, and what to look at.
fn suggested(
    pairs: &[(&Abstracted, &Abstracted)],
    unit: &Unit,
    memory: &Memory,
) -> (Message, Vec<Note>) {
    // What the source writes, and what the query writes in its place. Where a
    // slot is there more than once, the first is the one looked up.
    let mut renamed: Vec<(SlotKind, &str, &str)> = Vec::new();
    for (query, source) in pairs {
        for (index, partner) in partners(source, query).into_iter().enumerate() {
            let (Some(at), Some(slot)) = (partner, source.slots().get(index)) else {
                continue;
            };
            renamed.push((slot.kind, source.written(index), query.written(at)));
        }
    }
    let placeholders = |text: &Abstracted| -> Vec<String> {
        let slots = text.slots().iter().enumerate();
        slots
            .filter(|(_, slot)| slot.kind == SlotKind::Placeholder)
            .map(|(index, _)| text.written(index).to_owned())
            .collect()
    };
    let asked: Vec<String> = pairs
        .iter()
        .flat_map(|(query, _)| placeholders(query))
        .collect();
    let mut notes = Vec::new();
    let mut given: Vec<String> = Vec::new();
    let variants = unit.target.variants.iter().map(|variant| {
        let target = Abstracted::of(&variant.text, unit.target.syntax);
        let text = target.with(|index| {
            let kind = target.slots().get(index).map(|slot| slot.kind);
            let written = target.written(index);
            let found = renamed
                .iter()
                .find(|(other, from, _)| Some(*other) == kind && *from == written);
            if found.is_none()
                && kind == Some(SlotKind::Placeholder)
                && !asked.iter().any(|one| one == written)
            {
                let kept = Note::Kept(written.to_owned());
                if !notes.contains(&kept) {
                    notes.push(kept);
                }
            }
            found.map(|(_, _, to)| *to)
        });
        given.extend(placeholders(&Abstracted::of(&text, unit.target.syntax)));
        Variant {
            when: variant.when.clone(),
            text,
        }
    });
    let text = Message {
        syntax: unit.target.syntax,
        variants: variants.collect(),
    };
    for placeholder in asked {
        let missing = Note::Missing(placeholder.clone());
        if !given.contains(&placeholder) && !notes.contains(&missing) {
            notes.push(missing);
        }
    }
    if let Some(missing) = plurals(&text, memory) {
        notes.push(Note::Plurals(missing));
    }
    (text, notes)
}

/// The plural categories of the target language that a translation with
/// plural variants lacks, when it lacks any.
fn plurals(text: &Message, memory: &Memory) -> Option<Vec<&'static str>> {
    let has: Vec<&str> = text
        .variants
        .iter()
        .flat_map(|variant| &variant.when)
        .filter_map(|when| match when {
            When::Plural(category) => Some(category.as_str()),
            _ => None,
        })
        .collect();
    if has.is_empty() {
        return None;
    }
    let needed = PluralRules::cardinal(memory.target()).categories();
    let missing: Vec<&'static str> = needed
        .map(|(category, _)| category.name())
        .filter(|name| !has.contains(name))
        .collect();
    (!missing.is_empty()).then_some(missing)
}

#[cfg(test)]
mod tests;
