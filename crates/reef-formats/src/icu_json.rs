//! `icu-json`: messages by name, in objects within each other.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{Catalog, Entry, Key, Locale, Message, Syntax};

use crate::json::Json;
use crate::{Change, Error, File, Format, Order};

/// JSON with ICU messages, as next-intl reads it.
///
/// The names that lead to a text are its key, with a dot between them. A file
/// in the directory of its language puts its own name before them. An item of
/// an array is named by its place, from `0`.
pub(crate) struct IcuJson;

impl Format for IcuJson {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        read(file, |syntax, text| Message::new(syntax, text))
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        "{}\n".to_owned()
    }

    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error> {
        write(file, changes, order, |message, _| {
            match message.variants.as_slice() {
                [variant] => Ok(variant.text.clone()),
                _ => Err("an ICU message keeps its variants in its text"),
            }
        })
    }
}

/// The catalog of a file of messages by name, each read by `message`.
pub(crate) fn read(
    file: &File<'_>,
    message: impl Fn(Syntax, &str) -> Message,
) -> Result<Vec<Catalog>, Error> {
    let json = Json::parse(file.text)?;
    let prefix = prefix(file);
    let mut seen = BTreeSet::new();
    let entries = json.all_texts().into_iter().map(|(path, text)| Entry {
        key: Key::new(prefix.clone() + &path.join(".")),
        message: message(file.files.syntax, text),
        description: None,
        state: None,
        references: Vec::new(),
    });
    Ok(vec![Catalog {
        path: file.place.path.clone(),
        locale: file.place.locale.clone(),
        namespace: file.place.group().map(str::to_owned),
        entries: entries
            .filter(|entry| seen.insert(entry.key.clone()))
            .collect(),
    }])
}

/// A file of messages by name with `changes` made, a new one where `order`
/// says. `text` writes a message
/// as one string, given the one that is there now, or says why it cannot.
pub(crate) fn write(
    file: &File<'_>,
    changes: &[Change],
    order: Order<'_>,
    text: impl Fn(&Message, Option<&str>) -> Result<String, &'static str>,
) -> Result<String, Error> {
    let mut json = Json::parse(file.text)?;
    let prefix = prefix(file);
    // The names that lead to each key, which may have dots themselves, and
    // what is there.
    let mut paths: BTreeMap<String, (Vec<String>, Option<String>)> = BTreeMap::new();
    for (path, now) in json.all_texts() {
        let names = path.iter().map(|name| (*name).to_owned());
        paths
            .entry(path.join("."))
            .or_insert_with(|| (names.collect(), Some(now.to_owned())));
    }
    let flat = paths
        .values()
        .flat_map(|(path, _)| path)
        .any(|name| name.contains('.'));
    for change in changes {
        let (locale, key) = match change {
            Change::Put { locale, entry } => (locale, &entry.key),
            Change::Remove { locale, key } => (locale, key),
        };
        let refused = |why: &str| Error::Refused {
            key: key.clone(),
            why: why.to_owned(),
        };
        let inside = key.as_str().strip_prefix(&prefix);
        let name = inside
            .filter(|_| *locale == file.place.locale)
            .ok_or_else(|| refused("it belongs in another file"))?;
        let entry = match change {
            Change::Put { entry, .. } => entry,
            Change::Remove { .. } => {
                if let Some((path, _)) = paths.remove(name) {
                    json.remove(&names(&path));
                }
                continue;
            }
        };
        let (path, now) = paths.get(name).cloned().unwrap_or_else(|| {
            let path = if flat {
                vec![name.to_owned()]
            } else {
                name.split('.').map(str::to_owned).collect()
            };
            (path, None)
        });
        let new = text(&entry.message, now.as_deref()).map_err(refused)?;
        let spot = json.reach(&path).and_then(|reach| {
            let beside = order.beside(key, |other| {
                let (other, _) = paths.get(other.as_str().strip_prefix(&prefix)?)?;
                reach.name(other)
            })?;
            Some(reach.spot(beside))
        });
        if !json.set_at(&names(&path), &new, spot.as_ref()) {
            return Err(refused("another message is where its name leads"));
        }
        paths.insert(name.to_owned(), (path, Some(new)));
    }
    Ok(json.to_string())
}

/// What the file's name puts before its keys.
fn prefix(file: &File<'_>) -> String {
    file.place
        .group()
        .map(|group| format!("{group}."))
        .unwrap_or_default()
}

fn names(path: &[String]) -> Vec<&str> {
    path.iter().map(String::as_str).collect()
}
