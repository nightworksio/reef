//! `laravel-json`: Laravel's JSON lang files, a text for each source text.

use reef_model::{Catalog, Entry, Key, Locale};

use crate::json::{Json, Value};
use crate::{Change, Error, File, Format, Order, laravel};

/// `lang/nl.json`: each name is the text in the source language, as code
/// writes it in `__('Save')`, and its value the translation.
///
/// The keys have no namespace: Laravel puts those of every module and package
/// in one. A name with a dot in it is a key with a dot. A value that is not a
/// text is no message, and is kept as it is.
pub(crate) struct LaravelJson;

impl Format for LaravelJson {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let json = Json::parse(file.text)?;
        let entries = json
            .root()
            .members()
            .filter_map(|(name, value)| match value {
                Value::Text(_, text) => Some(Entry {
                    key: Key::new(name),
                    message: laravel::message(file.files.syntax, &file.place.locale, text),
                    description: None,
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

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        "{}\n".to_owned()
    }

    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error> {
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
            let old = match json.root().get(name) {
                Some(Value::Text(_, text)) => Some(text.as_str()),
                _ => None,
            };
            match change {
                Change::Put { entry, .. } => {
                    let text = laravel::written(locale, &entry.message, old)
                        .map_err(|why| refused(&why))?;
                    let path = [name.to_owned()];
                    let spot = json.reach(&path).and_then(|reach| {
                        let beside = order.beside(key, |other| {
                            let there = json.root().get(other.as_str());
                            there.map(|_| other.to_string())
                        })?;
                        Some(reach.spot(beside))
                    });
                    if !json.set_at(&[name], &text, spot.as_ref()) {
                        return Err(refused("its value is no text, and is kept as it is"));
                    }
                }
                // Only messages are taken out.
                Change::Remove { .. } if old.is_some() => json.remove(&[name]),
                Change::Remove { .. } => {}
            }
        }
        Ok(json.to_string())
    }
}
