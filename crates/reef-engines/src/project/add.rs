//! A new key, written with its source text into a catalog of the source
//! language, and nothing else of the catalog touched.
//!
//! [`add`] never writes over what is there: a key a catalog has, translated
//! or not, is refused, and what it writes is read back and held to what was
//! there before, so that a format in which a new message would change how
//! another is read refuses it too. Nothing is written: [`Added::file`] says
//! what the catalog was and is to be, for [`commit`](super::commit) to write.

use lunarlight_clock::Clock;
use lunarlight_files::Files;
use reef_checks::{Original, Said, conditions, said, validate_written};
use reef_config::{Checks, Config};
use reef_formats::{Change, File};
use reef_memory::{Abstracted, Score};
use reef_model::{Catalog, Entry, FormatId, Key, Locale, Message, Syntax, Variant};

use super::read::Reader;
use super::walk::{Read, walk};
use super::{Instead, Note, Project, Written, same};
use crate::validate::Problem;

/// The most keys with a similar source text that are named.
const NAMED: usize = 5;

/// A key to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct New {
    /// The key, as code asks for it.
    pub key: Key,
    /// Its text in the source language, or one for each of its plurals, each
    /// by its CLDR category.
    pub texts: Vec<Said>,
    /// What a translator should know of it, for a format that has a place
    /// for it.
    pub description: Option<String>,
    /// The catalog it goes in, by the path of its file in the source
    /// language. It names one the project has, and is never read as a path.
    /// Without one, it goes in the only catalog that takes it.
    pub catalog: Option<String>,
    /// Whether it is meant though another key says nearly the same.
    pub meant: bool,
}

/// What came of adding a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adding {
    /// It may be written.
    Added(Added),
    /// It is not written, and why.
    Refused(Unadded),
}

/// A key that may be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    /// Its catalog's file, as it was read and as it is to be.
    pub file: Written,
    /// Whether the description it was given is kept: a format may have no
    /// place for one.
    pub described: bool,
}

/// Why a key is not added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unadded {
    /// The key or one of its texts is empty.
    Empty,
    /// The project has the key already, in the catalogs at these paths.
    There(Vec<String>),
    /// These keys say nearly the same.
    Similar(Vec<Like>),
    /// The text does not hold up in the syntax of its catalog, or lacks a
    /// plural of the source language: what is wrong.
    Unsound(Vec<Problem>),
    /// The project has no catalog in the source language at the path named:
    /// those it has.
    NoCatalog(Vec<String>),
    /// These files of the source language cannot be read, so where the key
    /// belongs is not known.
    Unread(Vec<Note>),
    /// More than one catalog takes the key: their paths.
    Ambiguous(Vec<String>),
    /// No catalog can hold it: why, for each.
    Unwritable(Vec<Note>),
}

/// A key whose source text is nearly the one to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Like {
    /// Its catalog.
    pub path: String,
    /// The key.
    pub key: Key,
    /// Its source text that is most like it.
    pub text: String,
    /// How alike they are, in percent.
    pub percent: u8,
}

/// What a catalog makes of a new key.
enum Taking {
    /// It takes it.
    Takes(Added),
    /// It would, but for what is wrong with the text.
    Unsound(Vec<Problem>),
    /// It cannot hold it, and why; and what is wrong with the text besides.
    Cannot(String, Vec<Problem>),
}

/// What adding `new` to `project` comes to, where each file `instead` names is
/// as that has it, read at the time `clock` tells.
pub async fn add<F: Files>(
    project: &Project<'_, F>,
    instead: &Instead,
    new: &New,
    clock: &impl Clock,
) -> Adding {
    match added(project, instead, new, clock).await {
        Ok(added) => Adding::Added(added),
        Err(why) => Adding::Refused(why),
    }
}

async fn added<F: Files>(
    project: &Project<'_, F>,
    instead: &Instead,
    new: &New,
    clock: &impl Clock,
) -> Result<Added, Unadded> {
    let blank = |text: &str| text.trim().is_empty();
    if blank(new.key.as_str()) || new.texts.is_empty() || new.texts.iter().any(|t| blank(&t.text)) {
        return Err(Unadded::Empty);
    }
    let mut reader = Reader::over(project.files, instead);
    let walked = walk(project, &[], &mut reader, clock).await;
    let unread = walked.notes.into_iter().map(|(note, _)| note);
    let mut unread: Vec<Note> = unread.collect();
    let every = &walked.sources;
    let among: Vec<&Read<'_>> = match &new.catalog {
        Some(named) => {
            unread.retain(|note| note.path == *named);
            every
                .iter()
                .filter(|read| read.place.path == *named)
                .collect()
        }
        None => every.iter().collect(),
    };
    if !unread.is_empty() {
        return Err(Unadded::Unread(unread));
    }
    if among.is_empty() {
        return Err(Unadded::NoCatalog(every.iter().map(path).collect()));
    }
    let config = project.config;
    let source = &config.project.source;
    let there = among.iter().filter(|read| holds(read, source, &new.key));
    let there: Vec<String> = there.map(|read| path(read)).collect();
    if !there.is_empty() {
        return Err(Unadded::There(there));
    }
    let mut takers = Vec::new();
    let (mut cannot, mut unsound) = (Vec::new(), Vec::new());
    for read in among {
        match taking(read, config, new) {
            Taking::Cannot(what, problems) => {
                let path = path(read);
                cannot.push(Note { path, what });
                if unsound.is_empty() {
                    unsound = problems;
                }
            }
            other => takers.push((read, other)),
        }
    }
    // A key that starts with the name of its file, as Laravel's `auth.failed`
    // and i18next's `common:save` do, belongs there, also where a catalog
    // beside it takes any key.
    let named = |read: &Read<'_>| read.source.namespace.is_some();
    if takers.iter().any(|(read, _)| named(read)) {
        takers.retain(|(read, _)| named(read));
    }
    if takers.len() > 1 {
        let paths = takers.iter().map(|(read, _)| path(read));
        return Err(Unadded::Ambiguous(paths.collect()));
    }
    let added = match takers.pop() {
        Some((_, Taking::Takes(added))) => added,
        Some((_, Taking::Unsound(problems))) => return Err(Unadded::Unsound(problems)),
        // A format that cannot write a text says less of it than what is
        // wrong with it, such as a plural it lacks.
        _ if !unsound.is_empty() => return Err(Unadded::Unsound(unsound)),
        _ => return Err(Unadded::Unwritable(cannot)),
    };
    if !new.meant {
        let like = alike(every, new, config.mcp.similar);
        if !like.is_empty() {
            return Err(Unadded::Similar(like));
        }
    }
    Ok(added)
}

/// The path of the catalog `read` is of.
fn path(read: &Read<'_>) -> String {
    read.place.path.clone()
}

/// The file of `read`, holding `text`.
fn file<'r>(read: &'r Read<'_>, source: &'r Locale, text: &'r str) -> File<'r> {
    File {
        files: read.files,
        place: &read.place,
        source,
        text,
    }
}

/// Whether the file of `read` has something at `key`: a message in any of its
/// languages, or what it holds that is no message.
fn holds(read: &Read<'_>, source: &Locale, key: &Key) -> bool {
    let file = file(read, source, &read.text);
    let catalogs = read.format.read(&file).unwrap_or_default();
    let mut entries = catalogs.iter().flat_map(|catalog| &catalog.entries);
    let kept = read.format.kept(&file).unwrap_or_default();
    entries.any(|entry| entry.key == *key) || kept.iter().any(|kept| kept.key.as_ref() == Some(key))
}

/// What the catalog of `read` makes of `new`.
fn taking(read: &Read<'_>, config: &Config, new: &New) -> Taking {
    let source = &config.project.source;
    let entry = entry(read, new);
    // Held to the presets, whatever `[checks]` lets a catalog that is there
    // get away with: a new text that does not read is never written.
    let checks = Checks {
        set: std::collections::BTreeMap::new(),
        ..config.checks.clone()
    };
    let original = Original::of(&entry.message, read.files.format, source, None);
    let mut problems = validate_written(&original, &said(&entry), &checks);
    problems.retain(Problem::blocks);
    let change = Change::Put {
        locale: source.clone(),
        entry: entry.clone(),
    };
    let before = file(read, source, &read.text);
    let after = read.format.write(&before, &[change]);
    let after = after.map_err(|error| error.to_string());
    let held = after.and_then(|after| Ok((apart(read, source, &entry, &after)?, after)));
    match held {
        Err(why) => Taking::Cannot(why, problems),
        Ok(_) if !problems.is_empty() => Taking::Unsound(problems),
        Ok((new, after)) => Taking::Takes(Added {
            described: new.description == entry.description,
            file: Written {
                path: path(read),
                before: Some(read.text.clone().into_bytes()),
                after: after.into_bytes(),
            },
        }),
    }
}

/// `new` as the catalog of `read` holds a message.
fn entry(read: &Read<'_>, new: &New) -> Entry {
    let syntax = read.files.syntax;
    let counted = read.files.format == FormatId::VueI18n && syntax == Syntax::Plain;
    let variants = new.texts.iter().map(|said| {
        // vue-i18n's own forms are for a count of one and for any other.
        let when = match said.when.as_str() {
            "one" if counted => "=1",
            "other" if counted => "",
            when => when,
        };
        Variant {
            when: conditions(when),
            text: said.text.clone(),
        }
    });
    Entry {
        key: new.key.clone(),
        message: Message {
            syntax,
            variants: variants.collect(),
        },
        description: new.description.clone(),
        state: None,
        references: Vec::new(),
    }
}

/// Why a file cannot take a message its format wrote into it.
const OTHERWISE: &str = "it would not read back as it is written, or change another message";

/// `entry` as `after`, the file of `read` with it written in, reads it.
///
/// # Errors
///
/// [`OTHERWISE`], where it reads otherwise than it was written, or anything
/// else of the file reads otherwise than it did.
fn apart(read: &Read<'_>, source: &Locale, entry: &Entry, after: &str) -> Result<Entry, String> {
    let read_of = |text: &str| {
        let file = file(read, source, text);
        let catalogs = read.format.read(&file).ok()?;
        let kept = read.format.kept(&file).ok()?.into_iter();
        let kept: Vec<_> = kept.map(|kept| (kept.key, kept.what)).collect();
        Some((catalogs, kept))
    };
    let (was, mut now) = (read_of(&read.text), read_of(after));
    let new = now.as_mut();
    let new = new.and_then(|(catalogs, _)| taken(catalogs, source, &entry.key));
    let held = new.filter(|new| said(new) == said(entry) && now == was);
    held.ok_or_else(|| OTHERWISE.to_owned())
}

/// The message `key` of `source`, taken out of `catalogs`.
fn taken(catalogs: &mut [Catalog], source: &Locale, key: &Key) -> Option<Entry> {
    let mut catalogs = catalogs.iter_mut();
    let own = catalogs.find(|catalog| same(&catalog.locale, source))?;
    let at = own.entries.iter().position(|entry| entry.key == *key)?;
    Some(own.entries.remove(at))
}

/// The keys of `sources` whose source text is one of `new`'s for `least`
/// percent or more, the most alike first.
fn alike(sources: &[Read<'_>], new: &New, least: u8) -> Vec<Like> {
    let read = |text: &str, syntax: Syntax| {
        let text = text.trim_end().trim_end_matches(['.', '!', '?', ':', '…']);
        let read = Abstracted::of(text, syntax);
        let length = read.normal().len();
        (read, length)
    };
    let mut found = Vec::new();
    for source in sources {
        let syntax = source.files.syntax;
        let texts: Vec<_> = new.texts.iter().map(|s| read(&s.text, syntax)).collect();
        for entry in &source.source.entries {
            let scored = entry.message.variants.iter().filter_map(|variant| {
                let (theirs, length) = read(&variant.text, syntax);
                let percent = texts
                    .iter()
                    // A text much longer than another is never like it, and is
                    // not compared.
                    .filter(|(_, own)| near(*own, length, least))
                    .map(|(own, _)| Score::between(own, &theirs).percent)
                    .max()?;
                Some((percent, &variant.text))
            });
            let best = scored.max_by_key(|(percent, _)| *percent);
            if let Some((percent, text)) = best.filter(|(percent, _)| *percent >= least) {
                found.push(Like {
                    path: path(source),
                    key: entry.key.clone(),
                    text: text.clone(),
                    percent,
                });
            }
        }
    }
    found.sort_by_key(|like| std::cmp::Reverse(like.percent));
    found.truncate(NAMED);
    found
}

/// Whether texts of `one` and `other` characters may be alike for `least`
/// percent at all: the longer has at least as many edits as it has characters more. An empty one
/// is like nothing.
fn near(one: usize, other: usize, least: u8) -> bool {
    let (short, long) = (one.min(other), one.max(other));
    short > 0 && short.saturating_mul(100) >= long.saturating_mul(usize::from(least))
}

#[cfg(test)]
mod tests;
