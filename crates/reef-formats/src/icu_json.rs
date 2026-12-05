//! `icu-json`: messages by name, in objects within each other.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{Catalog, Entry, Key, Locale, Message};

use crate::json::Json;
use crate::{Change, Error, File, Format};

/// JSON with ICU messages, as next-intl reads it.
///
/// The names that lead to a text are its key, with a dot between them. A file
/// in the directory of its language puts its own name before them.
pub(crate) struct IcuJson;

impl Format for IcuJson {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let json = Json::parse(file.text)?;
        let prefix = prefix(file);
        let mut seen = BTreeSet::new();
        let entries = json.texts().into_iter().map(|(path, text)| Entry {
            key: Key::new(prefix.clone() + &path.join(".")),
            message: Message::new(file.files.syntax, text),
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

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        "{}\n".to_owned()
    }

    fn write(&self, file: &File<'_>, changes: &[Change]) -> Result<String, Error> {
        let mut json = Json::parse(file.text)?;
        let prefix = prefix(file);
        // The names that lead to each key, which may have dots themselves.
        let mut paths: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (path, _) in json.texts() {
            let names = path.iter().map(|name| (*name).to_owned());
            paths
                .entry(path.join("."))
                .or_insert_with(|| names.collect());
        }
        let flat = paths.values().flatten().any(|name| name.contains('.'));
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
                    if let Some(path) = paths.remove(name) {
                        json.remove(&names(&path));
                    }
                    continue;
                }
            };
            let [variant] = entry.message.variants.as_slice() else {
                return Err(refused("an ICU message keeps its variants in its text"));
            };
            let path = paths.entry(name.to_owned()).or_insert_with(|| {
                if flat {
                    vec![name.to_owned()]
                } else {
                    name.split('.').map(str::to_owned).collect()
                }
            });
            if !json.set(&names(path), &variant.text) {
                return Err(refused("another message is where its name leads"));
            }
        }
        Ok(json.to_string())
    }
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
