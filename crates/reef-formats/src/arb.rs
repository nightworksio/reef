//! `arb`: Flutter's Application Resource Bundles.

use reef_model::{Catalog, Entry, FormatId, Key, Locale};

use crate::json::{Json, Object, Value};
use crate::{Change, Error, File, Format};

/// An ARB file: a flat JSON object of ICU messages.
///
/// A name that starts with `@` is not a message. `@key` says what the message
/// `key` is, and its `description` is the message's. `@@locale` and the like
/// are about the whole file. A new message's description goes in a new `@key`
/// right after it, where Flutter's own files have it; that of a message that
/// had none goes at the end.
pub(crate) struct Arb;

impl Format for Arb {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let json = Json::parse(file.text)?;
        let root = json.root();
        let entries = root.members().filter_map(|(name, value)| match value {
            Value::Text(_, text) if !name.starts_with('@') => Some(Entry {
                key: Key::new(name),
                message: reef_model::Message::new(file.files.syntax, text.as_str()),
                description: description(root, name).map(str::to_owned),
                state: None,
                references: Vec::new(),
            }),
            _ => None,
        });
        Ok(vec![Catalog {
            path: file.place.path.clone(),
            locale: file.place.locale.clone(),
            namespace: None,
            entries: entries.collect(),
        }])
    }

    fn empty(&self, _: &Locale, locale: &Locale) -> String {
        let locale = FormatId::Arb.spell(locale);
        format!("{{\n  \"@@locale\": \"{locale}\"\n}}\n")
    }

    fn write(&self, file: &File<'_>, changes: &[Change]) -> Result<String, Error> {
        let mut json = Json::parse(file.text)?;
        for change in changes {
            let (locale, key) = match change {
                Change::Put { locale, entry } => (locale, &entry.key),
                Change::Remove { locale, key } => (locale, key),
            };
            let refused = |why: &str| Error::Refused {
                key: key.clone(),
                why: why.to_owned(),
            };
            if *locale != file.place.locale {
                return Err(refused("it belongs in another file"));
            }
            let name = key.as_str();
            let about = format!("@{name}");
            let entry = match change {
                Change::Put { entry, .. } => entry,
                Change::Remove { .. } => {
                    json.remove(&[name]);
                    json.remove(&[&about]);
                    continue;
                }
            };
            if name.starts_with('@') {
                return Err(refused("a name that starts with `@` is not a message"));
            }
            let [variant] = entry.message.variants.as_slice() else {
                return Err(refused("an ARB message keeps its variants in its text"));
            };
            if !variant.when.is_empty() {
                return Err(refused("an ARB message keeps its variants in its text"));
            }
            if !json.set(&[name], &variant.text) {
                return Err(refused("something else has its name"));
            }
            match &entry.description {
                Some(description) => {
                    if !json.set(&[&about, "description"], description) {
                        return Err(refused("something else is where its description goes"));
                    }
                }
                None if description(json.root(), name).is_some() => {
                    json.remove(&[&about, "description"]);
                }
                None => {}
            }
        }
        Ok(json.to_string())
    }
}

/// The description of the message `name`.
fn description<'j>(root: &'j Object<'_>, name: &str) -> Option<&'j str> {
    let Some(Value::Object(about)) = root.get(&format!("@{name}")) else {
        return None;
    };
    match about.get("description") {
        Some(Value::Text(_, description)) => Some(description),
        _ => None,
    }
}
