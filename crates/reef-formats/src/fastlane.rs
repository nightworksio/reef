//! `fastlane`: the store listings fastlane keeps, a message in each file.
//!
//! `fastlane/metadata/<language>/<field>.txt` is the App Store's, and
//! `fastlane/metadata/android/<language>/<field>.txt` and
//! `…/changelogs/<version>.txt` Google Play's. A file's key is its name
//! within the directory of its language, without `.txt`: `description`, or
//! `changelogs.100` for a version's changes. Its message is all of it, but
//! for the line ends it ends with, which are kept. An empty file has no
//! message.
//!
//! The directory of a language is named as the store names it: `nl-NL`
//! holds the project's `nl` where the store has no `nl` (see
//! [`Listing`](reef_model::Listing)).
//!
//! A web address, such as `support_url.txt`, is no message. Each store limits
//! how long a field may be, and [`Format::limit`] says by how much, for the
//! checks to hold a translation to.

use reef_model::{Catalog, Entry, Key, Listing, Locale, Message};

use crate::{Change, Error, File, Format, Limit, Order};

/// fastlane's store listings.
pub(crate) struct Fastlane;

/// The fields each store limits, and how long each may be.
const LIMITS: [(Listing, &str, Limit); 10] = [
    (Listing::AppStore, "name", Limit::characters(30)),
    (Listing::AppStore, "subtitle", Limit::characters(30)),
    (
        Listing::AppStore,
        "promotional_text",
        Limit::characters(170),
    ),
    (Listing::AppStore, "description", Limit::characters(4000)),
    (Listing::AppStore, "keywords", Limit::bytes(100)),
    (Listing::AppStore, "release_notes", Limit::characters(4000)),
    (Listing::Play, "title", Limit::characters(30)),
    (Listing::Play, "short_description", Limit::characters(80)),
    (Listing::Play, "full_description", Limit::characters(4000)),
    (Listing::Play, "changelogs", Limit::characters(500)),
];

/// The file's key, from its name within the directory of its language.
fn key(file: &File<'_>) -> String {
    let path = &file.place.path;
    let listing = Listing::of(path);
    let parts: Vec<&str> = path.split('/').collect();
    let locale = file.place.locale.canonical();
    let language = parts.iter().rposition(|part| {
        let locales = listing.locales(part);
        locales.iter().any(|named| named.canonical() == locale)
    });
    let name = language
        .and_then(|at| parts.get(at + 1..))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(
            parts
                .get(parts.len().saturating_sub(1)..)
                .unwrap_or_default(),
        )
        .join(".");
    name.strip_suffix(".txt").unwrap_or(&name).to_owned()
}

/// Whether a field is a web address, which is not translated.
fn is_address(key: &str) -> bool {
    key.ends_with("_url") || key == "video" || key == "apple_tv_privacy_policy"
}

/// The byte order mark a file begins with, and what is after it. Tools that each
/// put one before what they were given leave several, and none of them is text.
fn marked(text: &str) -> (&str, &str) {
    let rest = text.trim_start_matches('\u{feff}');
    (
        text.get(..text.len() - rest.len()).unwrap_or_default(),
        rest,
    )
}

/// The text of a file, and the line ends after it.
fn split(text: &str) -> (&str, &str) {
    let message = text.trim_end_matches(['\n', '\r']);
    (message, text.get(message.len()..).unwrap_or_default())
}

impl Format for Fastlane {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let key = key(file);
        let (_, text) = marked(file.text);
        let (message, _) = split(text);
        let entry = (!message.is_empty() && !is_address(&key)).then(|| Entry {
            key: Key::new(key),
            message: Message::new(file.files.syntax, message),
            description: None,
            state: None,
            references: Vec::new(),
        });
        Ok(vec![Catalog {
            path: file.place.path.clone(),
            locale: file.place.locale.clone(),
            namespace: None,
            entries: entry.into_iter().collect(),
        }])
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        String::new()
    }

    fn write_in(&self, file: &File<'_>, changes: &[Change], _: Order<'_>) -> Result<String, Error> {
        let name = key(file);
        let (bom, text) = marked(file.text);
        let mut text = text.to_owned();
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
            if key.as_str() != name {
                if matches!(change, Change::Remove { .. }) {
                    continue;
                }
                return Err(refused(
                    "a file of a store listing holds the one field it is named after",
                ));
            }
            match change {
                Change::Remove { .. } => text.clear(),
                Change::Put { entry, .. } => {
                    if is_address(&name) {
                        return Err(refused("a web address is not translated"));
                    }
                    let [variant] = entry.message.variants.as_slice() else {
                        return Err(refused("a field of a store listing has one text"));
                    };
                    let new = &variant.text;
                    if !split(new).1.is_empty() || new.starts_with('\u{feff}') {
                        return Err(refused(
                            "a field ends at its last word: the file's line end is kept",
                        ));
                    }
                    let (_, end) = split(&text);
                    let end = if text.is_empty() {
                        "\n".to_owned()
                    } else {
                        end.to_owned()
                    };
                    text = format!("{new}{end}");
                }
            }
        }
        Ok(format!("{bom}{text}"))
    }

    fn limit(&self, file: &File<'_>, key: &Key) -> Option<Limit> {
        let listing = Listing::of(&file.place.path);
        let field = key.as_str().split('.').next().unwrap_or_default();
        LIMITS
            .iter()
            .find(|(of, name, _)| *of == listing && *name == field)
            .map(|(_, _, limit)| *limit)
    }
}
