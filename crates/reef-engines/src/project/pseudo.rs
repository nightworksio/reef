//! The test language of a project: what `reef pseudo` does, without the files
//! of any one host.
//!
//! [`pseudo`] reads every catalog in the source language and makes the catalog
//! of the test language beside it, by the paths and the formats a translation
//! has. Each is made anew from its source, so that the same source gives the
//! same bytes and a changed one changes its own messages.
//!
//! It is no translation, and nothing takes it for one: `reef.toml` may not name
//! it among its languages, its files are taken out of the paths every other
//! command reads a project by ([`untested`]), and it has no sidecar and no place
//! in the memory.
//!
//! A file is one Reef wrote where [`RECORD`] has the digest of its very bytes.
//! Any other that stands in the way may be somebody's translation: then nothing
//! at all is written. A file Reef wrote that has no source any more, or is of
//! another tag than the one `reef.toml` has now, is removed.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lunarlight_clock::Clock;
use lunarlight_crypto::Digest;
use lunarlight_files::Files;
use reef_checks::{Original, conditions};
use reef_config::Config;
use reef_formats::{Change, Error, File, Order, places};
use reef_model::{CatalogFiles, Entry, FormatId, Key, Message, Variant, When};

use super::apply::replaced;
use super::finish::Written;
use super::pictures::MARKS;
use super::read::{Reader, bytes};
use super::walk::{Read, walk};
use super::{Note, Project, Unread};

/// Where the digest of each file of the test language is kept, from the
/// project's root.
pub const RECORD: &str = ".reef/pseudo.json";

/// The test language of a project, as it is to be written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pseudo {
    /// Each catalog to write, in the order of their paths.
    pub files: Vec<Written>,
    /// How many catalogs are already as they would be written.
    pub same: usize,
    /// Each file Reef wrote that is to be removed, and what it holds.
    pub gone: Vec<(String, Vec<u8>)>,
    /// How many messages the catalogs have, those as they are among them.
    pub messages: usize,
    /// Each message left out of its catalog, which the app then shows in the
    /// source language.
    pub passed: Vec<Passed>,
    /// Each catalog passed over, and why.
    pub notes: Vec<Note>,
    /// The paths the catalogs are at, as `.gitignore` writes them, with that
    /// of the record.
    pub ignored: Vec<String>,
    /// The record as it was read: nothing where there was none.
    before: Option<Vec<u8>>,
    /// The digest of each file that needs no writing.
    kept: BTreeMap<String, String>,
    /// The key of each marked text, the first being number 1, where its texts
    /// are marked and not of the test language.
    marks: Option<Vec<Key>>,
}

/// A message that is not written in the test language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passed {
    /// The catalog it would be in.
    pub path: String,
    /// Its key.
    pub key: Key,
    /// Why it is not.
    pub why: String,
}

/// Why no test language is made, and nothing is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unmade {
    /// A file it needs cannot be read.
    Unread(Unread),
    /// A file Reef did not write, or somebody changed since, stands at each of
    /// these paths.
    Taken(Vec<String>),
}

impl fmt::Display for Unmade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unread(unread) => unread.fmt(f),
            Self::Taken(paths) => write!(
                f,
                "nothing is written, as these files are not as `reef pseudo` wrote them, and may \
                 be translations: {}; give the test language another tag, with `locale` in \
                 `[pseudo]`, or remove them",
                paths.join(", ")
            ),
        }
    }
}

impl std::error::Error for Unmade {}

/// `config` for a project whose one other language is its test language.
fn alone(config: &Config) -> Config {
    let mut config = config.clone();
    config.project.locales = vec![config.pseudo.locale.clone()];
    config
}

/// `paths` without the files of the test language of `config`, whoever wrote
/// them, and without every file [`RECORD`] has the digest of, whatever language
/// `config` calls the test language by now: to every other command they are not
/// there. `read` answers what a file holds.
#[must_use]
pub fn untested(
    config: &Config,
    mut paths: Vec<String>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<String> {
    let project = alone(config).project;
    let catalogs = project.catalogs.iter();
    let tested: BTreeSet<String> = catalogs
        .flat_map(|files| places(&project, files, &paths))
        .filter(|place| config.pseudo.is(&place.locale))
        .map(|place| place.path)
        .collect();
    // One that does not read is `reef pseudo`'s to say.
    let record = read(RECORD).and_then(|text| recorded(&text).ok());
    let record = record.unwrap_or_default();
    let wrote = |path: &String| {
        let known = record.get(path);
        known.is_some_and(|known| read(path).is_some_and(|now| digest(&now) == *known))
    };
    paths.retain(|path| !tested.contains(path) && !wrote(path));
    paths
}

/// The digest of each file Reef wrote, by its path, as the text of [`RECORD`]
/// has them.
///
/// # Errors
///
/// That it is no such text.
fn recorded(text: &[u8]) -> Result<BTreeMap<String, String>, String> {
    serde_json::from_slice(text).map_err(|error| {
        format!(
            "it cannot be read: {error}; remove it and the files of the test language, and run \
             `reef pseudo` again"
        )
    })
}

/// What tells the bytes of a file from any other's.
fn digest(bytes: impl AsRef<[u8]>) -> String {
    Digest::of(bytes).hex()
}

/// The test language of `project`, made from its catalogs in the source
/// language; or, to `remove` it, none, with every file of it to be removed.
///
/// # Errors
///
/// A record that cannot be read, and a file that stands in the way and is not
/// as Reef wrote it.
pub async fn pseudo<F: Files>(
    project: &Project<'_, F>,
    remove: bool,
    clock: &impl Clock,
) -> Result<Pseudo, Unmade> {
    let made = Pseudo::default();
    written(project, made, remove, clock).await
}

/// The source's own texts in the place of the test language of `project`,
/// each with a number around it that no page shows, and the file [`MARKS`] of
/// the key each number is: what the app runs in while its texts are
/// photographed. [`pseudo`] writes the test language over it, or removes it.
///
/// # Errors
///
/// As [`pseudo`] says.
pub async fn marked<F: Files>(
    project: &Project<'_, F>,
    clock: &impl Clock,
) -> Result<Pseudo, Unmade> {
    let made = Pseudo {
        marks: Some(Vec::new()),
        ..Pseudo::default()
    };
    written(project, made, false, clock).await
}

/// `made`, which says how each text is written, with what it writes.
async fn written<F: Files>(
    project: &Project<'_, F>,
    made: Pseudo,
    remove: bool,
    clock: &impl Clock,
) -> Result<Pseudo, Unmade> {
    let unread = |path: &str, what| {
        let path = path.to_owned();
        Unmade::Unread(Unread { path, what })
    };
    let before = bytes(project.files, RECORD).await;
    let before = before.map_err(|what| unread(RECORD, what))?;
    let record = recorded(before.as_deref().unwrap_or(b"{}"));
    let mut record = record.map_err(|what| unread(RECORD, what))?;
    let mut made = Pseudo { before, ..made };
    let texts = if remove {
        BTreeMap::new()
    } else {
        made.catalogs(project, clock).await
    };
    let mut taken = Vec::new();
    for (path, after) in texts {
        let now = bytes(project.files, &path).await;
        let now = now.map_err(|what| unread(&path, what))?;
        let wrote = record.remove(&path);
        let after = after.into_bytes();
        if now.as_ref() == Some(&after) {
            made.same += 1;
            made.kept.insert(path, digest(&after));
        } else if now.is_none() || now.as_deref().map(digest) == wrote {
            made.files.push(Written {
                path,
                before: now,
                after,
            });
        } else {
            taken.push(path);
        }
    }
    if !taken.is_empty() {
        return Err(Unmade::Taken(taken));
    }
    for (path, wrote) in record {
        match bytes(project.files, &path).await {
            Ok(None) => {}
            Ok(Some(now)) if digest(&now) == wrote => made.gone.push((path, now)),
            _ => made.notes.push(Note {
                path,
                what: "it is no longer written, and is left, as it is not as `reef pseudo` wrote \
                       it"
                .to_owned(),
            }),
        }
    }
    Ok(made)
}

impl Pseudo {
    /// Whether no test language was written here before.
    #[must_use]
    pub const fn is_first(&self) -> bool {
        self.before.is_none()
    }

    /// The text of each catalog of the test language, by its path.
    async fn catalogs<F: Files>(
        &mut self,
        project: &Project<'_, F>,
        clock: &impl Clock,
    ) -> BTreeMap<String, String> {
        let config = &alone(project.config);
        let mut reader = Reader::new(project.files);
        // By all its languages: a translation is no source.
        let walked = walk(project, &[], &mut reader, clock).await;
        self.notes
            .extend(walked.notes.into_iter().map(|(note, _)| note));
        for files in &config.project.catalogs {
            if let Some(why) = never(files.format) {
                self.notes.push(Note {
                    path: files.path.clone(),
                    what: why.to_owned(),
                });
            }
        }
        let mut texts = BTreeMap::new();
        let mut ignored = BTreeSet::new();
        let wanted = |read: &&Read<'_>| config.pseudo.formats.contains(&read.files.format);
        for read in walked.sources.iter().filter(wanted) {
            match self.catalog(config, read) {
                Ok((path, text)) => {
                    // Of two sources with one place, a translation is of
                    // the first.
                    texts.entry(path).or_insert(text);
                    ignored.insert(pattern(config, read.files));
                }
                Err(what) => self.notes.push(Note {
                    path: read.place.path.clone(),
                    what,
                }),
            }
        }
        self.ignored = ignored.into_iter().collect();
        self.ignored.push(format!("/{RECORD}"));
        if let Some(marks) = &self.marks {
            let keys: Vec<&str> = marks.iter().map(Key::as_str).collect();
            let keys = serde_json::to_string_pretty(&keys).unwrap_or_default();
            texts.insert(MARKS.to_owned(), keys + "\n");
            self.ignored.push(format!("/{MARKS}"));
        }
        texts
    }

    /// The path and the text of the catalog beside `read`.
    ///
    /// # Errors
    ///
    /// Why it has none.
    fn catalog(&mut self, config: &Config, read: &Read<'_>) -> Result<(String, String), String> {
        let (files, locale) = (read.files, &config.pseudo.locale);
        let path = read.place.translated(files, locale);
        let found = path.and_then(|path| {
            let place = places(&config.project, files, std::slice::from_ref(&path));
            place.into_iter().find(|place| place.locale == *locale)
        });
        let place = found.ok_or_else(|| format!("it has no place for `{locale}` beside it"))?;
        let source = &config.project.source;
        let start = File {
            files,
            place: &read.place,
            source,
            text: &read.text,
        };
        let text = read.format.start(&start, locale);
        let file = File {
            files,
            place: &place,
            source,
            text: &text,
        };
        let mut seen = BTreeSet::new();
        let mut entries = Vec::new();
        for entry in &read.source.entries {
            let mut texts = entry.message.variants.iter();
            if texts.all(|variant| variant.text.is_empty()) || !seen.insert(&entry.key) {
                continue;
            }
            let name = self.marks.as_mut().map(|marks| {
                marks.push(entry.key.clone());
                marks.len().to_string()
            });
            match message(config, files.format, entry, name.as_deref()) {
                Ok(message) => entries.push((entry, message)),
                Err(why) => self.pass(&place.path, &entry.key, why),
            }
        }
        // A format names the message it cannot hold, and then writes none:
        // that one is left out, and the others are written.
        let order = Order::of(&read.order);
        loop {
            let changes: Vec<Change> = entries
                .iter()
                .flat_map(|(entry, message)| changes(config, files.format, entry, message))
                .collect();
            let error = match read.format.write_in(&file, &changes, order) {
                Ok(text) => {
                    self.messages += entries.len();
                    return Ok((place.path, text));
                }
                Err(error) => error,
            };
            let refused = match &error {
                Error::Refused { key, why } => {
                    let at = entries.iter().position(|(entry, _)| entry.key == *key);
                    at.map(|at| (at, why.clone()))
                }
                _ => None,
            };
            let Some((at, why)) = refused else {
                return Err(format!("no test language can be made of it: {error}"));
            };
            let (entry, _) = entries.remove(at);
            self.pass(&place.path, &entry.key, why);
        }
    }

    fn pass(&mut self, path: &str, key: &Key, why: String) {
        self.passed.push(Passed {
            path: path.to_owned(),
            key: key.clone(),
            why,
        });
    }

    /// Writes the test language through `files`, each file only where it is
    /// still what was read, and answers each that was left, with why. The
    /// record is written last, with what was written.
    pub async fn write<F: Files>(self, files: &F) -> Vec<(String, String)> {
        let mut left = Vec::new();
        let mut record = self.kept;
        let gone = self.gone.iter().map(|(path, now)| (path, Some(now), None));
        let written = self.files.iter();
        let written = written.map(|file| (&file.path, file.before.as_ref(), Some(&file.after)));
        for (path, before, after) in gone.chain(written) {
            let now = match replaced(files, path, before, after).await {
                Ok(()) => after,
                Err(why) => {
                    left.push((path.clone(), why));
                    before
                }
            };
            record.extend(now.map(|now| (path.clone(), digest(now))));
        }
        let after = serde_json::to_vec_pretty(&record).unwrap_or_default();
        let after = (!record.is_empty()).then(|| [after.as_slice(), b"\n"].concat());
        if after != self.before {
            let wrote = replaced(files, RECORD, self.before.as_ref(), after.as_ref()).await;
            left.extend(wrote.err().map(|why| (RECORD.to_owned(), why)));
        }
        left
    }
}

/// Why no catalog of `format` is written in the test language, whatever
/// `reef.toml` says.
const fn never(format: FormatId) -> Option<&'static str> {
    match format {
        FormatId::Xcstrings => Some(
            "it holds every language in one file, which is yours; Xcode has test languages of \
             its own, in the options of a scheme's Run",
        ),
        FormatId::Strings | FormatId::Stringsdict => {
            Some("Reef reads this kind of file, and does not write it")
        }
        FormatId::Fastlane => Some("no app shows a store listing"),
        FormatId::Lunarlight => {
            Some("a crate names each language it is built with, and a test language is none")
        }
        _ => None,
    }
}

/// The catalogs of `files` in the test language, as `.gitignore` names them
/// from the project's root.
fn pattern(config: &Config, files: &CatalogFiles) -> String {
    let spelled = files.format.spell(&config.pseudo.locale);
    format!("/{}", files.path.replace("{locale}", &spelled))
}

/// The message of `entry`, of a catalog of `format`, in the test language of
/// `config`: a text for each category that language needs, or its own texts
/// marked as `name` where there is one.
///
/// # Errors
///
/// Why one of its texts cannot be written.
fn message(
    config: &Config,
    format: FormatId,
    entry: &Entry,
    name: Option<&str>,
) -> Result<Message, String> {
    let syntax = entry.message.syntax;
    let counted = matches!(format, FormatId::LaravelPhp | FormatId::LaravelJson);
    let texts: Vec<(Vec<When>, String)> = if counted {
        by_count(&entry.message)
    } else {
        let original = Original::of(&entry.message, format, &config.pseudo.locale, None);
        let expected = original.expected().into_iter();
        let texts = expected.map(|when| (conditions(&when), original.source_of(&when).to_owned()));
        texts.collect()
    };
    let variants = texts.into_iter().map(|(when, text)| {
        let text = match name {
            Some(name) => reef_context::marked(&text, syntax, format, name)?,
            None => reef_context::pseudo(&text, syntax, format, &config.pseudo.writes)?,
        };
        Ok(Variant { when, text })
    });
    Ok(Message {
        syntax,
        variants: variants.collect::<Result<_, String>>()?,
    })
}

/// The texts of a message of Laravel, each with the counts it is for.
///
/// Laravel has a list of the tags whose plurals it knows, no test language is
/// on it, and it shows any other the first plural for every count. Counts it
/// reads in every language, so the text for one is written with `{1}`, and the
/// one for the most with `[0,*]`, which is asked after it.
fn by_count(message: &Message) -> Vec<(Vec<When>, String)> {
    let count = |from, to| vec![When::Count { from, to }];
    let mut texts = Vec::new();
    let mut plurals = Vec::new();
    for variant in &message.variants {
        // Laravel takes the space off a text after a count.
        let text = variant.text.as_str();
        match variant.when.as_slice() {
            [When::Plural(category)] => plurals.push((category, text.trim())),
            when => texts.push((when.to_vec(), text.to_owned())),
        }
    }
    // Laravel shows the first text of a plural, and none after it.
    let first = |wanted: &str| {
        let found = plurals.iter().find(|(category, _)| *category == wanted);
        found.map(|(_, text)| (*text).to_owned())
    };
    let last = plurals.last().map_or("", |(category, _)| category.as_str());
    if let Some(most) = first(last) {
        let one = first("one").filter(|_| last != "one");
        texts.extend(one.map(|one| (count(Some(1), Some(1)), one)));
        // One text alone is for every count as it is.
        let when = if texts.is_empty() {
            Vec::new()
        } else {
            count(Some(0), None)
        };
        texts.push((when, most));
    }
    texts
}

/// What writes `message` as that of `entry`: its source first, where a file of
/// `format` keeps one beside each translation.
fn changes(config: &Config, format: FormatId, entry: &Entry, message: &Message) -> Vec<Change> {
    let source = (format == FormatId::Xliff).then(|| Change::Put {
        locale: config.project.source.clone(),
        entry: entry.clone(),
    });
    let written = Change::Put {
        locale: config.pseudo.locale.clone(),
        entry: Entry {
            key: entry.key.clone(),
            message: message.clone(),
            description: None,
            state: None,
            references: Vec::new(),
        },
    };
    source.into_iter().chain([written]).collect()
}
