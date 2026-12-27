//! Every usage of a project, and which keys of its catalogs they are.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::Key;

use crate::{Confidence, Mention, Pattern, Problem, Scanned, Settings, Usage, Written};

/// What asks whether there is a text, and shows none.
const ASKS: [&str; 4] = ["has", "hasForLocale", "te", "$te"];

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

    /// Whether one of them has the namespace of `target`: what is before `::`,
    /// or the `:` of i18next. What has none is the project's own.
    fn have_namespace(&self, target: &Pattern) -> bool {
        let Some((namespace, _)) = target.prefix().split_once(':') else {
            return true;
        };
        let start = format!("{namespace}:");
        let mut from = self.keys.range(Key::new(start.clone())..);
        from.next()
            .is_some_and(|key| key.as_str().starts_with(&start))
    }

    /// Every key.
    pub fn iter(&self) -> impl Iterator<Item = &Key> {
        self.keys.iter()
    }
}

/// Code that asks for a key no catalog has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unknown<'i> {
    /// Where, and for which.
    pub usage: &'i Usage,
    /// Whether that is certain. It is not where the code builds the key, where
    /// the key may be meant as the text itself, where the call says what is
    /// shown in its place or may be another than the framework's, or where no key of the project has its namespace,
    /// which may be a package's.
    pub sure: bool,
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
        let missing =
            |usage: &&Usage| matches!(usage.key, Written::Literal(_)) && !self.finds(keys, usage);
        self.usages.iter().filter(missing).collect()
    }

    /// Whether `keys`, or the messages the component of `usage` keeps for
    /// itself, have one that it may be.
    fn finds(&self, keys: &Keys, usage: &Usage) -> bool {
        let local = self.local.get(&usage.file);
        let here = |target: &Pattern| {
            let mut local = local.into_iter().flatten();
            local.any(|key| target.matches(key))
        };
        let mut targets = usage.targets.iter();
        targets.any(|target| here(target) || keys.matching(target).next().is_some())
    }

    /// The usages that show a key no catalog has, in their order: whoever uses
    /// the app sees the key.
    ///
    /// One whose key is built of nothing that is written out is not among
    /// them, nor one that only asks whether there is a text, nor one that is
    /// declared: the framework's own keys, and those `dynamic` of `[scan]`
    /// names, are somewhere else.
    #[must_use]
    pub fn unknown<'i>(&'i self, keys: &Keys) -> Vec<Unknown<'i>> {
        let shows = |usage: &&Usage| {
            let call = usage.call.rsplit(['.', ':']).next().unwrap_or_default();
            !ASKS.contains(&call) && usage.key != Written::Unknown
        };
        let declared = |usage: &&Usage| {
            let mut targets = usage.targets.iter();
            targets.any(|target| self.declared.iter().any(|named| meet(named, target)))
        };
        let unknown = self.usages.iter().filter(shows);
        let unknown = unknown.filter(|usage| !declared(usage) && !self.finds(keys, usage));
        let unknown = unknown.map(|usage| Unknown {
            usage,
            sure: usage.confidence == Confidence::High
                && !usage.is_text()
                && !usage.fallback
                && usage
                    .targets
                    .iter()
                    .any(|target| keys.have_namespace(target)),
        });
        unknown.collect()
    }
}

/// Whether the keys `declared` stands for may be some of those of `target`.
fn meet(declared: &Pattern, target: &Pattern) -> bool {
    let (one, other) = (declared.prefix(), target.prefix());
    match (declared.as_literal(), target.as_literal()) {
        (_, Some(key)) => declared.matches(key),
        (Some(key), None) => target.matches(key),
        (None, None) => one.starts_with(other) || other.starts_with(one),
    }
}
