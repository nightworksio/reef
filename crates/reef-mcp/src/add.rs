//! `add`: a key that is not there, with its source text.

use std::collections::BTreeMap;

use reef_checks::Said;
use reef_engines::project::{self, Added, Adding, New, Note, Unadded};
use reef_model::Key;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Reef;
use crate::answer::{Answer, Answered, Words, found, notes, short};

/// What `add` is asked.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Add {
    key: String,
    text: Option<String>,
    plural: Option<BTreeMap<String, String>>,
    description: Option<String>,
    catalog: Option<String>,
    #[serde(default)]
    meant: bool,
}

/// The most catalogs a refusal names.
const NAMED: usize = 50;

/// The plural categories in CLDR's order, which every catalog lists them in.
const CATEGORIES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

impl Reef {
    pub(crate) async fn add(&self, asked: Add) -> Answered {
        let texts = match (asked.text, asked.plural) {
            (Some(text), None) => vec![Said::new("", &text)],
            (None, Some(plural)) => {
                let each = CATEGORIES.iter().filter_map(|category| {
                    let text = plural.get(*category)?;
                    Some(Said::new(category, text))
                });
                each.collect()
            }
            _ => {
                return Err(Answer::refused(
                    "text",
                    "Give `text` or `plural`, one of the two.",
                    json!({}),
                ));
            }
        };
        let described = asked.description.is_some();
        let new = New {
            key: Key::new(asked.key),
            texts,
            description: asked.description,
            catalog: asked.catalog,
            meant: asked.meant,
        };
        let _writing = self.writing.lock().await;
        let reading = self.reading(None).await?;
        let project = self.project(&reading);
        let adding = project::add(&project, &reading.instead, &new, &self.clock).await;
        let added = match adding {
            Adding::Added(added) => added,
            Adding::Refused(why) => return Err(refused(why)),
        };
        self.insert(&reading, &added.file).await?;
        Ok(self.added(&new, &added, described))
    }

    /// That `new` is added, and what is left to do.
    fn added(&self, new: &New, added: &Added, described: bool) -> Answer {
        let mut words = Words::new(
            "The key is added with its source text, and nothing else of the catalog was changed. \
             Ask for it in the code now, as the project does elsewhere.",
        );
        if described && !added.described {
            words =
                words.and("The catalog's format has no place for a description, so none is kept.");
        }
        if self.stored.is_some() {
            words = words.and("It is in the project's store: `reef sync` writes it into the file.");
        }
        let locales = &self.config.project.locales;
        if !locales.is_empty() {
            words = words.and("It is not translated yet into the languages of `untranslated`.");
        }
        let locales: Vec<String> = locales.iter().map(ToString::to_string).collect();
        let data = json!({
            "key": new.key.as_str(),
            "catalog": added.file.path,
            "untranslated": locales,
        });
        Answer::new(words, data)
    }
}

/// Why a key is not added, and what to do.
fn refused(why: Unadded) -> Answer {
    let named = |paths: Vec<String>| -> Value { paths.into_iter().take(NAMED).collect() };
    let said = |said: &[Note]| {
        let said = said.iter();
        notes(said.map(|note| (note.path.as_str(), note.what.as_str())))
    };
    match why {
        Unadded::Empty => Answer::refused(
            "empty",
            "A key and each of its texts say something. Write what is to be shown.",
            json!({}),
        ),
        Unadded::There(paths) => Answer::refused(
            "there",
            "The key is there already, and nothing was changed. See what it says with `show`: use \
             it where that is the text you need, or choose another key.",
            json!({ "catalogs": named(paths) }),
        ),
        Unadded::Similar(like) => Answer::refused(
            "similar",
            "Nothing was added: another key says nearly the same. Use it. Only where the two may \
             one day differ, or this one is shown as something else, call this again with \
             `meant` set to true.",
            json!({
                "similar": like
                    .iter()
                    .map(|like| json!({
                        "key": short(like.key.as_str()),
                        "catalog": like.path,
                        "text": short(&like.text),
                        "percent": like.percent,
                    }))
                    .collect::<Vec<_>>(),
            }),
        ),
        Unadded::Unsound(problems) => Answer::refused(
            "unsound",
            "Nothing was added: the text does not hold up in its catalog's syntax, or its plurals \
             are not those of the source language. Put right what `found` names.",
            json!({ "found": found(&problems) }),
        ),
        Unadded::NoCatalog(paths) => Answer::refused(
            "no_such_catalog",
            "The project has no such catalog in its source language. Name one of `catalogs`, as \
             it is written there.",
            json!({ "catalogs": named(paths) }),
        ),
        Unadded::Unread(unread) => Answer::refused(
            "unread",
            "A catalog does not read, so it is not known whether the key is there or belongs \
             there. Put it right, or name another in `catalog`.",
            json!({ "unread": said(&unread) }),
        ),
        Unadded::Ambiguous(paths) => Answer::refused(
            "ambiguous",
            "More than one catalog takes the key. Name one of `catalogs` in `catalog`: the one \
             that has the keys the same code uses.",
            json!({ "catalogs": named(paths) }),
        ),
        Unadded::Unwritable(cannot) => Answer::refused(
            "unwritable",
            "No catalog can hold it: `why` says so for each. Often the key is to start with the \
             name of its file, or a key within it has the place. Reef makes no new file for a key.",
            json!({ "why": said(&cannot) }),
        ),
    }
}

#[cfg(test)]
mod tests;
