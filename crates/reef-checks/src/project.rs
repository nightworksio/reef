//! A whole project held to the gate, as `reef check` holds it.
//!
//! A caller reads the project, as `reef_engines::project::gather` does on
//! the files port, and hands in what it read: each catalog in the source
//! language, the catalog of each language it is translated into with the
//! keys whose source changed since, the glossary and the style guides, and
//! what the code uses. Nothing here reads a file.

use std::collections::{BTreeMap, BTreeSet};

use lunarlight_doctor::Report;
use reef_config::{Check, Config, Severity};
use reef_formats::{Faulty, Library, Limit};
use reef_memory::{Glossary, StyleGuide};
use reef_model::{Catalog, Entry, FormatId, Key, Locale};

use crate::names;
use crate::original::{Original, Said};
use crate::problem::Problem;
use crate::report::{Asked, Found, Said as Saying, reported};
use crate::rules::{Guides, guided};
use crate::sources::Unsourced;
use crate::text::{checked, validate_written};

/// A catalog in the source language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Its file, from the project's root.
    pub path: String,
    /// The format of its file.
    pub format: FormatId,
    /// What its file holds.
    pub catalog: Catalog,
    /// The keys its file has something at that is no message, and that Reef
    /// keeps as it is, as texts PHP joins. The app shows it, so code that asks
    /// for one asks for what is there.
    pub kept: Vec<Key>,
    /// What the library that shows its messages finds wrong with them.
    pub faults: Vec<Faulty>,
    /// What that library holds a translation of each message to.
    pub libraries: BTreeMap<Key, Library>,
}

impl Source {
    /// Its message `entry`, as its translation in `target` is held to it.
    #[must_use]
    pub fn original(&self, entry: &Entry, target: &Target) -> Original {
        let limit = target.limits.get(&entry.key).copied();
        let into = &target.catalog.locale;
        Original {
            library: self.libraries.get(&entry.key).cloned(),
            ..Original::of(&entry.message, self.format, into, limit)
        }
    }
}

/// The catalog of one language a catalog of the source language is
/// translated into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Which of the project's sources it translates.
    pub source: usize,
    /// Its file, from the project's root, there or not.
    pub path: String,
    /// What its file holds: nothing where there is no file yet.
    pub catalog: Catalog,
    /// The keys whose translation is outdated: its source changed since.
    pub outdated: BTreeSet<Key>,
    /// How long the translation of each key may be, where its place says.
    pub limits: BTreeMap<Key, Limit>,
}

/// What reading a file said of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The file, from the project's root.
    pub path: String,
    /// What it said.
    pub what: String,
}

/// What the code of a project uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Usages {
    /// What a scan of it found.
    Scanned(Used),
    /// The code was not read, and why: `unused`, `unknown` and `hardcoded`
    /// are then skipped.
    Unscanned(String),
}

/// What a scan of the code of a project found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Used {
    /// The keys some code uses, declares as used or mentions.
    pub keys: BTreeSet<Key>,
    /// The keys code asks for that no catalog has, by file and then by line.
    pub unknown: Vec<Unknown>,
    /// The names of the values code passes into the text of a key, of each
    /// that every one of them is known of.
    pub passed: BTreeMap<Key, Vec<String>>,
    /// The keys code hands to a helper that may pass other values into their
    /// texts than are known.
    pub handed: BTreeSet<Key>,
    /// The texts code shows that no translation reaches.
    pub hardcoded: Vec<Hardcoded>,
}

/// A text the code shows as it is written there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hardcoded {
    /// What it says.
    pub text: String,
    /// The file, from the project's root.
    pub path: String,
    /// The line, from 1.
    pub line: u32,
}

/// A place in code that asks for a key no catalog has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown {
    /// The key as the code writes it, with `*` for what it builds.
    pub key: String,
    /// The file, from the project's root.
    pub path: String,
    /// The line, from 1.
    pub line: u32,
    /// Whether it is certain that the key is not there.
    pub sure: bool,
}

impl Usages {
    /// Why the code of a project is not read for its checks, where `config`
    /// gives no reason to or no way to: none where it is to be read.
    #[must_use]
    pub fn unread(config: &Config) -> Option<Self> {
        let checks = &config.checks;
        let off = |check| checks.severity(check, &config.project.source) == Severity::Off;
        let unkeyed = off(Check::Unused) && off(Check::Unknown) && checks.unsure == Severity::Off;
        if unkeyed && !config.looks_for_text() {
            let why = "`unused`, `unknown` and `hardcoded` are off";
            return Some(Self::Unscanned(why.to_owned()));
        }
        config.frameworks.is_empty().then(|| {
            Self::Unscanned(
                "no framework is named in `frameworks` of `[scan]`, so nothing says how the code \
                 asks for a key or shows a text; name them, or set `unused`, `unknown` and \
                 `hardcoded` to `\"off\"` in `[checks]`"
                    .to_owned(),
            )
        })
    }
}

/// A project as the gate reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    /// Every catalog in the source language.
    pub sources: Vec<Source>,
    /// Every catalog it is translated into.
    pub targets: Vec<Target>,
    /// The glossary, where the project has one.
    pub glossary: Option<Glossary>,
    /// The style guide of each language that has one.
    pub styles: BTreeMap<Locale, StyleGuide>,
    /// The files that were passed over while it was read, and why: what they
    /// hold is not checked, and fails the gate.
    pub passed: Vec<Note>,
    /// The state sidecars that cannot be read, and why: their catalogs are
    /// held to every check but `outdated`, and each fails the gate.
    pub unkept: Vec<Note>,
    /// The keys of a catalog that two branches moved apart in its sidecar.
    pub conflicts: Vec<Note>,
    /// What has no source, and so is not among the catalogs: a `[[catalog]]`
    /// without one fails the gate, and a file without one is an orphan.
    pub unsourced: Unsourced,
}

/// What the gate says of `project`, configured by `config`, whose code uses
/// what `usages` says: a finding for each problem, of the severity
/// `[checks]` gives it in its language, under the check it fails.
#[must_use]
pub fn check(project: &Project, config: &Config, usages: &Usages) -> Report {
    let mut found = Vec::new();
    let source = &config.project.source;
    let severity = |check: Check, locale: &Locale| config.checks.severity(check, locale);
    for catalog in &project.sources {
        syntax(catalog, config, &mut found);
        faults(catalog, config, &mut found);
        if let (Usages::Scanned(used), wanted) = (usages, severity(Check::Unused, source)) {
            let unused = keys(&catalog.catalog).filter(|entry| !used.keys.contains(&entry.key));
            let unused: Vec<Key> = unused.map(|entry| entry.key.clone()).collect();
            let path = catalog.path.as_str();
            listed(&mut found, Check::Unused, wanted, path, source, unused);
        }
    }
    if let Usages::Scanned(used) = usages {
        // What was passed over may have the key, and so may a catalog that was
        // not found.
        let whole = project.passed.is_empty() && project.unsourced.catalogs.is_empty();
        let severity = severity(Check::Unknown, source);
        unknown(
            &used.unknown,
            whole,
            (severity, config.checks.unsure),
            source,
            &mut found,
        );
        if config.looks_for_text() {
            hardcoded(&used.hardcoded, project, config, &mut found);
        }
    }
    for target in &project.targets {
        let Some(of) = project.sources.get(target.source) else {
            continue;
        };
        let guides = Guides {
            glossary: project.glossary.as_ref(),
            style: project.styles.get(&target.catalog.locale),
        };
        let used = match usages {
            Usages::Scanned(used) => Some(used),
            Usages::Unscanned(_) => None,
        };
        held((of, target), used, guides, config, &mut found);
    }
    for (path, locale) in &project.unsourced.files {
        let severity = severity(Check::Orphans, locale);
        if severity != Severity::Off {
            found.push(Found {
                check: Check::Orphans,
                severity,
                path: path.clone(),
                locale: locale.clone(),
                said: Saying::Unsourced,
            });
        }
    }
    let checked = Checked {
        messages: project
            .sources
            .iter()
            .map(|of| keys(&of.catalog).count())
            .sum(),
        catalogs: project.sources.len(),
        locales: project
            .targets
            .iter()
            .map(|target| &target.catalog.locale)
            .collect::<BTreeSet<_>>()
            .len(),
    };
    reported(project, config, usages, found, &checked)
}

/// How much was checked.
pub(crate) struct Checked {
    pub(crate) messages: usize,
    pub(crate) catalogs: usize,
    pub(crate) locales: usize,
}

/// The entries of `catalog` that are messages: each key once, the first, and
/// none whose texts are all empty.
pub(crate) fn keys(catalog: &Catalog) -> impl Iterator<Item = &Entry> {
    let mut seen = BTreeSet::new();
    catalog
        .entries
        .iter()
        .filter(move |entry| !blank(entry) && seen.insert(&entry.key))
}

/// Whether every text of `entry` is empty.
fn blank(entry: &Entry) -> bool {
    let mut variants = entry.message.variants.iter();
    variants.all(|variant| variant.text.is_empty())
}

/// A finding of `check` for `keys`, all in the file at `path`, where there
/// are any.
fn listed(
    found: &mut Vec<Found>,
    check: Check,
    severity: Severity,
    path: &str,
    locale: &Locale,
    keys: Vec<Key>,
) {
    if severity != Severity::Off && !keys.is_empty() {
        found.push(Found {
            check,
            severity,
            path: path.to_owned(),
            locale: locale.clone(),
            said: Saying::Keys(keys),
        });
    }
}

/// A finding for each key that is `unknown` in a file, where it is certain, and
/// one for each file of those that are not: each as serious as `severity` says,
/// for the one and for the other. None is certain but where the catalogs were
/// read `whole`.
fn unknown(
    unknown: &[Unknown],
    whole: bool,
    (sure, unsure): (Severity, Severity),
    source: &Locale,
    found: &mut Vec<Found>,
) {
    let mut lines: BTreeMap<(&str, bool), BTreeMap<&str, Vec<u32>>> = BTreeMap::new();
    for one in unknown {
        let of = lines.entry((&one.path, one.sure && whole)).or_default();
        of.entry(&one.key).or_default().push(one.line);
    }
    for ((path, is_sure), keys) in lines {
        let severity = if is_sure { sure } else { unsure };
        if severity == Severity::Off {
            continue;
        }
        let asked = keys.into_iter().map(|(key, mut lines)| {
            lines.sort_unstable();
            Asked {
                key: key.to_owned(),
                lines,
            }
        });
        let mut said = |asked: Vec<Asked>| {
            found.push(Found {
                check: Check::Unknown,
                severity,
                path: path.to_owned(),
                locale: source.clone(),
                said: Saying::Asked {
                    asked,
                    sure: is_sure,
                },
            });
        };
        if is_sure {
            asked.for_each(|asked| said(vec![asked]));
        } else {
            said(asked.collect());
        }
    }
}

/// A finding for each file that shows a text of its own. One for each text
/// would bury what else the gate says of an app that has hundreds, and fill the
/// few annotations a forge shows with the first file's.
///
/// A name alone is none: a translator has nothing to do with it. It is one
/// where the glossary keeps it in every language, or the project's own
/// translations do.
fn hardcoded(texts: &[Hardcoded], project: &Project, config: &Config, found: &mut Vec<Found>) {
    let source = &config.project.source;
    let severity = config.checks.severity(Check::Hardcoded, source);
    let glossary = project.glossary.iter();
    let terms = glossary.flat_map(|glossary| &glossary.terms);
    let mut kept: BTreeSet<&str> = terms
        .filter(|term| term.keep)
        .map(|term| term.source.as_str())
        .collect();
    if config.hardcoded.learn_names {
        let texts = texts.iter().map(|one| bare(&one.text));
        kept.extend(names::kept(project, &texts.collect()));
    }
    let mut files: BTreeMap<&str, BTreeMap<&str, Vec<u32>>> = BTreeMap::new();
    let texts = texts.iter();
    for one in texts.filter(|one| !kept.contains(bare(&one.text))) {
        let of = files.entry(&one.path).or_default();
        of.entry(&one.text).or_default().push(one.line);
    }
    for (path, texts) in files {
        let mut written: Vec<Asked> = texts
            .into_iter()
            .map(|(text, mut lines)| {
                lines.sort_unstable();
                Asked {
                    key: text.to_owned(),
                    lines,
                }
            })
            .collect();
        written.sort_by(|one, other| one.lines.cmp(&other.lines));
        found.push(Found {
            check: Check::Hardcoded,
            severity,
            path: path.to_owned(),
            locale: source.clone(),
            said: Saying::Written(written),
        });
    }
}

/// `text` without the marks around it.
fn bare(text: &str) -> &str {
    text.trim_matches(|character: char| !character.is_alphanumeric())
}

/// Each message of a catalog in the source language that does not read.
fn syntax(of: &Source, config: &Config, found: &mut Vec<Found>) {
    let source = &config.project.source;
    for entry in keys(&of.catalog) {
        let original = Original::of(&entry.message, of.format, source, None);
        let problems = validate_written(&original, &original.texts, &config.checks);
        for problem in problems.into_iter().filter(|p| p.check == Check::Syntax) {
            texts(found, &of.path, source, &entry.key, problem);
        }
    }
}

/// Each message of a catalog in the source language that the library that
/// shows it finds fault with.
fn faults(of: &Source, config: &Config, found: &mut Vec<Found>) {
    let source = &config.project.source;
    for faulty in &of.faults {
        let check = checked(faulty.fault.kind);
        let severity = config.checks.severity(check, source);
        if severity != Severity::Off {
            let problem = Problem {
                check,
                severity,
                when: String::new(),
                what: faulty.fault.what.clone(),
            };
            texts(found, &faulty.path, source, &faulty.key, problem);
        }
    }
}

/// A finding of `problem`, in the text of `key` in `path`.
fn texts(found: &mut Vec<Found>, path: &str, locale: &Locale, key: &Key, problem: Problem) {
    found.push(Found {
        check: problem.check,
        severity: problem.severity,
        path: path.to_owned(),
        locale: locale.clone(),
        said: Saying::Text {
            key: key.clone(),
            problem,
        },
    });
}

/// `target` held to its source, `of`: what is missing, what is not in the
/// source, what is outdated, and each translation, text by text, by what the
/// code that is `used` passes into it.
fn held(
    (of, target): (&Source, &Target),
    used: Option<&Used>,
    guides: Guides<'_>,
    config: &Config,
    found: &mut Vec<Found>,
) {
    let checks = &config.checks;
    let locale = &target.catalog.locale;
    let path = target.path.as_str();
    let translated: BTreeMap<&Key, &Entry> = keys(&target.catalog)
        .map(|entry| (&entry.key, entry))
        .collect();
    let sources: BTreeSet<&Key> = of.catalog.entries.iter().map(|e| &e.key).collect();
    let missing = keys(&of.catalog).filter(|entry| !translated.contains_key(&entry.key));
    let missing = missing.map(|entry| entry.key.clone()).collect();
    listed(
        found,
        Check::Missing,
        checks.severity(Check::Missing, locale),
        path,
        locale,
        missing,
    );
    let orphans = target.catalog.entries.iter().map(|entry| &entry.key);
    let mut seen = BTreeSet::new();
    let orphans = orphans.filter(|key| !sources.contains(key) && seen.insert(*key));
    listed(
        found,
        Check::Orphans,
        checks.severity(Check::Orphans, locale),
        path,
        locale,
        orphans.cloned().collect(),
    );
    let outdated = keys(&target.catalog).filter(|entry| target.outdated.contains(&entry.key));
    listed(
        found,
        Check::Outdated,
        checks.severity(Check::Outdated, locale),
        path,
        locale,
        outdated.map(|entry| entry.key.clone()).collect(),
    );
    for entry in keys(&of.catalog) {
        let Some(translation) = translated.get(&entry.key) else {
            continue;
        };
        let names = used.and_then(|used| used.passed.get(&entry.key));
        let original = Original {
            passed: names.cloned().unwrap_or_default(),
            handed: names.is_none() && used.is_some_and(|used| used.handed.contains(&entry.key)),
            ..of.original(entry, target)
        };
        for problem in message(&original, &said(translation), guides, config) {
            texts(found, path, locale, &entry.key, problem);
        }
    }
}

/// The texts of `entry`, each by its condition, as the checks read them.
#[must_use]
pub fn said(entry: &Entry) -> Vec<Said> {
    let variants = entry.message.variants.iter();
    variants
        .map(|variant| Said::new(&crate::written(&variant.when), &variant.text))
        .collect()
}

/// What the gate finds wrong with `texts` as a person's translation of
/// `original`, in a catalog: each rule of [`validate_written`] and of
/// [`guided`], as serious as `config` makes it in the language, those it
/// turns off left out. An absent or empty text is as serious as `missing`
/// is there, as it is a translation the catalog does not have yet; a text
/// that is there and wrong is not lowered with it.
///
/// It is what [`check`] holds each translation of a catalog to, and what the
/// editor shows of one and holds one to before it is written.
#[must_use]
pub fn message(
    original: &Original,
    texts: &[Said],
    guides: Guides<'_>,
    config: &Config,
) -> Vec<Problem> {
    let checks = &config.checks;
    let mut problems = validate_written(original, texts, checks);
    problems.extend(guided(original, texts, guides, checks));
    problems
        .into_iter()
        .map(|mut problem| {
            if problem.check == Check::Missing {
                problem.severity = checks.severity(Check::Missing, &original.into);
            }
            problem
        })
        .filter(|problem| problem.severity != Severity::Off)
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
