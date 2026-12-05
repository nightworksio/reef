//! Every usage of a project, and which keys of its catalogs they are.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::Key;

use crate::{Mention, Pattern, Problem, Scanned, Settings, Usage, Written};

/// The keys of a project's catalogs, as code would ask for them: `auth.failed`,
/// `tax::page.title`, `common:save`, or the source text of Laravel's JSON.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keys {
    keys: BTreeSet<Key>,
}

impl FromIterator<Key> for Keys {
    fn from_iter<I: IntoIterator<Item = Key>>(keys: I) -> Self {
        Self {
            keys: keys.into_iter().collect(),
        }
    }
}

impl Keys {
    /// The keys that `target` may be.
    ///
    /// A key that is written out is that key, and every key under it, as
    /// `__('auth')` gives every message of `auth.php` and `$tm('menu')` every
    /// message under `menu`. A pattern is every key it matches.
    pub fn matching<'k>(&'k self, target: &'k Pattern) -> impl Iterator<Item = &'k Key> {
        let exact = target.as_literal().map(Key::new);
        let exact = exact.and_then(|key| self.keys.get(&key));
        let under = target.as_literal().map(|key| format!("{key}."));
        let start = under.clone().unwrap_or_else(|| target.prefix().to_owned());
        let from = self.keys.range(Key::new(start.clone())..);
        let below = from.take_while(move |key| key.as_str().starts_with(&start));
        let below = below.filter(move |key| under.is_some() || target.matches(key.as_str()));
        exact.into_iter().chain(below)
    }

    /// Every key.
    pub fn iter(&self) -> impl Iterator<Item = &Key> {
        self.keys.iter()
    }
}

/// Every usage of a project, with what could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    files: usize,
    usages: Vec<Usage>,
    /// The keys each component keeps messages for itself.
    local: BTreeMap<String, BTreeSet<String>>,
    problems: Vec<Problem>,
    declared: Vec<Pattern>,
    mentions: Vec<Mention>,
    /// Whether the mentions count as uses.
    mentioned: bool,
}

impl Index {
    /// An index of no file yet, whose dynamic keys `settings` declare.
    #[must_use]
    pub fn new(settings: &Settings) -> Self {
        Self {
            files: 0,
            usages: Vec::new(),
            local: BTreeMap::new(),
            problems: Vec::new(),
            declared: settings.declared().to_vec(),
            mentions: Vec::new(),
            mentioned: settings.mentions(),
        }
    }

    /// Adds what was found in the file at `path`.
    pub fn add(&mut self, path: &str, scanned: Scanned) {
        self.files += 1;
        self.usages.extend(scanned.usages);
        self.problems.extend(scanned.problems);
        self.mentions.extend(scanned.mentions);
        if !scanned.local.is_empty() {
            let local = self.local.entry(path.to_owned()).or_default();
            local.extend(scanned.local);
        }
    }

    /// How many files were read.
    #[must_use]
    pub fn files(&self) -> usize {
        self.files
    }

    /// Every usage, by file in the order they were added.
    #[must_use]
    pub fn usages(&self) -> &[Usage] {
        &self.usages
    }

    /// What could not be read, so that usages may be missing.
    #[must_use]
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// The texts with the shape of a key outside a call that takes one.
    #[must_use]
    pub fn mentions(&self) -> &[Mention] {
        &self.mentions
    }

    /// The keys that count as used without a usage.
    #[must_use]
    pub fn declared(&self) -> &[Pattern] {
        &self.declared
    }

    /// The keys of `keys` that `usage` may be.
    #[must_use]
    pub fn found<'k>(&self, keys: &'k Keys, usage: &'k Usage) -> BTreeSet<&'k Key> {
        let targets = usage.targets.iter();
        targets.flat_map(|target| keys.matching(target)).collect()
    }

    /// The keys of `keys` that code uses, that are declared as used, or that
    /// code mentions where mentions count.
    #[must_use]
    pub fn used<'k>(&'k self, keys: &'k Keys) -> BTreeSet<&'k Key> {
        let targets = self.usages.iter().flat_map(|usage| &usage.targets);
        let targets = targets.chain(&self.declared);
        let mut used: BTreeSet<&Key> = targets.flat_map(|target| keys.matching(target)).collect();
        let mentions = self.mentions.iter().filter(|_| self.mentioned);
        for mention in mentions {
            let start = Key::new(mention.key.pattern().prefix());
            let near = keys.keys.range(start.clone()..);
            let near = near.take_while(|key| key.as_str().starts_with(start.as_str()));
            used.extend(near.filter(|key| mention.covers(key.as_str())));
        }
        used
    }

    /// The keys of `keys` that no code uses, in their order.
    #[must_use]
    pub fn unused<'k>(&'k self, keys: &'k Keys) -> Vec<&'k Key> {
        let used = self.used(keys);
        keys.iter().filter(|key| !used.contains(key)).collect()
    }

    /// The usages whose key is written out and is in no catalog, nor in the
    /// component's own `<i18n>` block.
    ///
    /// Laravel shows a key that it does not find as it is, so a key that is a
    /// sentence, `__('Save changes')`, may be meant as its own source text:
    /// [`Usage::is_text`] says which it looks like.
    #[must_use]
    pub fn missing<'i>(&'i self, keys: &Keys) -> Vec<&'i Usage> {
        let missing = |usage: &&Usage| {
            let local = self.local.get(&usage.file);
            let here = |target: &Pattern| {
                let key = target.as_literal().unwrap_or_default();
                local.is_some_and(|local| local.contains(key))
            };
            matches!(usage.key, Written::Literal(_))
                && !(usage.targets.iter())
                    .any(|target| here(target) || keys.matching(target).next().is_some())
        };
        self.usages.iter().filter(missing).collect()
    }
}
