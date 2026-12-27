//! The messages of a language: narrowed to those somebody looks for, and the
//! ones before and after a message.

use crate::api::{Listed, Place, Queue};
use crate::walk::{Step, nearest};

/// Where a key two branches moved apart stands, as the server says it.
pub const CONFLICT: &str = "conflict";

/// What a queue is narrowed to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Narrowed {
    /// The state its messages stand in, or any.
    pub state: Option<String>,
    /// The words each has, in its key, its source, its translation or the
    /// path of its catalog.
    pub find: String,
}

impl Narrowed {
    /// Whether `listed` has every word looked for, however it is cased.
    fn has(&self, listed: &Listed) -> bool {
        let translation = listed.translation.as_deref().unwrap_or_default();
        let texts = [&listed.key, &listed.source, translation, &listed.path];
        let texts = texts.map(str::to_lowercase);
        let find = self.find.to_lowercase();
        let mut words = find.split_whitespace();
        words.all(|word| texts.iter().any(|text| text.contains(word)))
    }

    /// Whether `listed` is one looked for.
    #[must_use]
    pub fn fits(&self, listed: &Listed) -> bool {
        let state = self.state.as_ref();
        state.is_none_or(|state| *state == listed.state) && self.has(listed)
    }
}

/// How many messages stand in a state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Count {
    /// The state, or none for every message.
    pub state: Option<String>,
    /// How many there are.
    pub count: usize,
}

/// Where a message is among those a queue is narrowed to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Around {
    /// The one before it.
    pub previous: Option<Place>,
    /// The one after it.
    pub next: Option<Place>,
}

impl Queue {
    /// Each message `narrowed` looks for.
    #[must_use]
    pub fn narrowed(&self, narrowed: &Narrowed) -> Vec<Listed> {
        let messages = self.messages.iter();
        let fitting = messages.filter(|listed| narrowed.fits(listed));
        fitting.cloned().collect()
    }

    /// How many messages with the words of `narrowed` there are, and how many
    /// of them stand in each of `states`; conflicts come first where there
    /// are any, as they are settled first.
    #[must_use]
    pub fn counts(&self, states: &[String], narrowed: &Narrowed) -> Vec<Count> {
        let messages = self.messages.iter();
        let found: Vec<&Listed> = messages.filter(|listed| narrowed.has(listed)).collect();
        let count = |state: &str| {
            let standing = found.iter().filter(|listed| listed.state == state);
            Count {
                state: Some(state.to_owned()),
                count: standing.count(),
            }
        };
        let all = Count {
            state: None,
            count: found.len(),
        };
        let apart = Some(count(CONFLICT)).filter(|conflicts| conflicts.count > 0);
        let each = states.iter().map(|state| count(state));
        [all].into_iter().chain(apart).chain(each).collect()
    }

    /// The messages `narrowed` looks for before and after the one at `place`,
    /// which need not be one of them any more: it may just have been
    /// translated.
    #[must_use]
    pub fn around(&self, place: &Place, narrowed: &Narrowed) -> Around {
        let at = |listed: &Listed| listed.path == place.path && listed.key == place.key;
        let Some(at) = self.messages.iter().position(at) else {
            return Around::default();
        };
        let to = |step| {
            let found = nearest(&self.messages, at, step, |listed| narrowed.fits(listed));
            let listed = self.messages.get(found?)?;
            Some(listed.at(&place.locale))
        };
        Around {
            previous: to(Step::Previous),
            next: to(Step::Next),
        }
    }

    /// Where in the list `narrowed` looks for the message `key` of the catalog
    /// at `path` is, or, where it is looked for no more, the one that came
    /// after it, or the last: where somebody who comes back goes on.
    #[must_use]
    pub fn back(&self, path: &str, key: &str, narrowed: &Narrowed) -> Option<usize> {
        let mut messages = self.messages.iter();
        let at = messages.position(|listed| listed.path == path && listed.key == key)?;
        let fitting = |messages: &[Listed]| {
            let messages = messages.iter();
            messages.filter(|listed| narrowed.fits(listed)).count()
        };
        let before = fitting(self.messages.get(..at)?);
        let last = fitting(&self.messages).checked_sub(1)?;
        Some(before.min(last))
    }

    /// The queue with the message at `place` standing in `state`, translated
    /// as `translation`: what a save made of it, before it is read again.
    pub fn moved(&mut self, place: &Place, state: &str, translation: Option<&str>) {
        let mut messages = self.messages.iter_mut();
        let at = |listed: &&mut Listed| listed.path == place.path && listed.key == place.key;
        if let Some(listed) = messages.find(at) {
            state.clone_into(&mut listed.state);
            listed.translation = translation.map(str::to_owned);
        }
    }
}

impl Listed {
    /// Where the message is, in the language `locale`.
    #[must_use]
    pub fn at(&self, locale: &str) -> Place {
        Place {
            locale: locale.to_owned(),
            path: self.path.clone(),
            key: self.key.clone(),
        }
    }
}

#[cfg(test)]
mod tests;
