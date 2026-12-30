//! `laravel-php`: Laravel's lang files, PHP that returns arrays of texts.
//!
//! `lunarlight-facts` reads the PHP and says where each element, key and value
//! is. A change replaces, adds or takes out the bytes of one element, so every
//! other byte stays as it is: comments, quotes, commas and `array(…)`.

mod layout;
mod literal;
mod tree;

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{Catalog, Entry, Key, Locale};

use self::layout::Style;
use self::tree::{Array, Node, Source};
use crate::{Beside, Change, Edits, Error, File, Format, Kept, Order, laravel};

/// The most names a key may lead through. `lunarlight-facts` reads no file
/// whose arrays are deeper.
const DEEPEST: usize = 48;

/// The most times a key may be written in one file for it to be taken out.
/// The file is read again after each.
const COPIES: usize = 100;

/// Laravel's lang files: `lang/en/auth.php`, and those of modules and
/// packages.
///
/// A key is the file's name and the keys that lead to a text, with a dot
/// between them: `auth.failed`. A module's or a package's starts with its
/// name: `tax::page.title`.
pub(crate) struct LaravelPhp;

impl Format for LaravelPhp {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let source = Source::parse(file.text)?;
        let names = Names::of(file);
        let mut seen = BTreeSet::new();
        let found = source.messages();
        let entries = found.messages.into_iter().map(|(path, text)| Entry {
            key: names.key(&path),
            message: laravel::message(file.files.syntax, &file.place.locale, text),
            description: None,
            state: None,
            references: Vec::new(),
        });
        Ok(vec![Catalog {
            path: file.place.path.clone(),
            locale: file.place.locale.clone(),
            entries: entries
                .filter(|entry| seen.insert(entry.key.clone()))
                .collect(),
            namespace: names.namespace,
        }])
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        "<?php\n\nreturn [];\n".to_owned()
    }

    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error> {
        let names = Names::of(file);
        let mut text = file.text.to_owned();
        let mut source = Source::parse(&text)?;
        for change in changes {
            let (locale, key) = match change {
                Change::Put { locale, entry } => (locale, &entry.key),
                Change::Remove { locale, key } => (locale, key),
            };
            let refused = |why: &str| Error::Refused {
                key: key.clone(),
                why: why.to_owned(),
            };
            let name = key
                .as_str()
                .strip_prefix(&names.prefix)
                .filter(|_| *locale == file.place.locale)
                .ok_or_else(|| refused("it belongs in another file"))?;
            let path = path(&source, name);
            if path.len() > DEEPEST {
                return Err(refused("its key leads through too many arrays"));
            }
            if let Change::Put { entry, .. } = change {
                let old = text_at(&source, &path);
                let new =
                    laravel::written(locale, &entry.message, old).map_err(|why| refused(&why))?;
                let style = Style::of(&text, &source);
                let beside = |array: &Array, group: &[String]| {
                    order.beside(key, |other| {
                        let other = other.as_str().strip_prefix(&names.prefix)?;
                        let inside = group.iter().try_fold(other, |rest, name| {
                            rest.strip_prefix(name.as_str())?.strip_prefix('.')
                        })?;
                        array.leading(inside)
                    })
                };
                let edits = put(&text, &source, &path, (&new, &style), &beside);
                if let Some(edits) = edits.map_err(refused)? {
                    text = edits.apply(&text);
                    source = Source::parse(&text)?;
                }
                continue;
            }
            // Taking out a key that is written twice takes out both.
            for copies in 0.. {
                let Some(edits) = remove(&text, &source, &path) else {
                    break;
                };
                if copies == COPIES {
                    return Err(refused("it is written too many times to be taken out"));
                }
                text = edits.apply(&text);
                source = Source::parse(&text)?;
            }
        }
        Ok(text)
    }

    fn kept(&self, file: &File<'_>) -> Result<Vec<Kept>, Error> {
        let source = Source::parse(file.text)?;
        let names = Names::of(file);
        let ends: Vec<usize> = file.text.match_indices('\n').map(|(at, _)| at).collect();
        // Counted from one.
        let line = |at: usize| ends.binary_search(&at).unwrap_or_else(|before| before) + 1;
        let kept = source.messages().kept.into_iter().map(|unread| Kept {
            line: line(unread.at),
            key: unread.path.map(|path| names.key(&path)),
            what: unread.what.to_owned(),
        });
        Ok(kept.collect())
    }
}

/// What a file's place puts before its keys.
struct Names {
    /// `tax::page` for a module's `page.php`, and `auth` for `auth.php`.
    namespace: Option<String>,
    /// The namespace and a dot, or nothing.
    prefix: String,
}

impl Names {
    fn of(file: &File<'_>) -> Self {
        let group = file.place.group();
        let namespace = match (file.place.namespace(file.files), group) {
            (Some(module), Some(group)) => Some(format!("{module}::{group}")),
            (_, group) => group.map(str::to_owned),
        };
        Self {
            prefix: namespace
                .as_ref()
                .map(|namespace| format!("{namespace}."))
                .unwrap_or_default(),
            namespace,
        }
    }

    fn key(&self, path: &[&str]) -> Key {
        Key::new(self.prefix.clone() + &path.join("."))
    }
}

/// The names that lead to `name` in the file: those of the message or the
/// kept value that has it, or else one for each part between its dots. Where
/// a name in the file has a dot in it, a new key keeps its dots.
fn path(source: &Source, name: &str) -> Vec<String> {
    let found = source.messages();
    let kept = found.kept.into_iter().filter_map(|unread| unread.path);
    let mut paths: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for path in found.messages.into_iter().map(|(path, _)| path).chain(kept) {
        paths.entry(path.join(".")).or_insert(path);
    }
    if let Some(path) = paths.get(name) {
        return path.iter().map(|name| (*name).to_owned()).collect();
    }
    if paths.values().flatten().any(|name| name.contains('.')) {
        vec![name.to_owned()]
    } else {
        name.split('.').map(str::to_owned).collect()
    }
}

/// The text at `path`, where there is one.
fn text_at<'s>(source: &'s Source, path: &[String]) -> Option<&'s str> {
    let mut array = &source.root;
    let (last, before) = path.split_last()?;
    for name in before {
        match array.get(name)?.1.value {
            Node::Array(ref inner) => array = inner,
            _ => return None,
        }
    }
    match &array.get(last)?.1.value {
        Node::Text { text, .. } => Some(text),
        _ => None,
    }
}

/// Which element of an array, the one its names lead to, a new one goes beside.
type Placed<'p> = &'p dyn Fn(&Array, &[String]) -> Option<Beside<usize>>;

/// Makes the value at `path` the text `value`, written as PHP in `style`, and
/// put where `beside` says where it is new.
fn put(
    text: &str,
    source: &Source,
    path: &[String],
    (value, style): (&str, &Style),
    beside: Placed<'_>,
) -> Result<Option<Edits>, &'static str> {
    let mut array = &source.root;
    let mut depth = 0;
    while let Some(name) = path.get(depth)
        && let Some((_, item)) = array.get(name)
    {
        let last = depth + 1 == path.len();
        match &item.value {
            Node::Array(inner) if !last => array = inner,
            Node::Text {
                at,
                quote,
                text: old,
            } if last => {
                if old == value {
                    return Ok(None);
                }
                let written = text.get(at.clone()).unwrap_or_default();
                let mut edits = Edits::default();
                let new = literal::changed(written, *quote, old, value, style.quoting);
                edits.replace(at.clone(), new);
                return Ok(Some(edits));
            }
            Node::Kept { .. } if last => return Err("its value is PHP that Reef keeps as it is"),
            _ => return Err("another message is where its name leads"),
        }
        depth += 1;
    }
    let (group, rest) = path.split_at(depth);
    let beside = beside(array, group);
    let edits = layout::insert(text, array, rest, (value, style), beside);
    Ok(Some(edits))
}

/// Takes out the text at `path`, and the arrays that leaves empty, but not the
/// one the file returns.
fn remove(text: &str, source: &Source, path: &[String]) -> Option<Edits> {
    let mut chain = Vec::new();
    let mut array = &source.root;
    for (depth, name) in path.iter().enumerate() {
        let (at, item) = array.get(name)?;
        chain.push((array, at));
        match &item.value {
            Node::Array(inner) if depth + 1 < path.len() => array = inner,
            Node::Text { .. } if depth + 1 == path.len() => {}
            _ => return None,
        }
    }
    let (mut array, mut at) = chain.pop()?;
    while array.items.len() == 1
        && let Some(outer) = chain.pop()
    {
        (array, at) = outer;
    }
    layout::remove(text, array, at)
}
