//! `i18next`: messages by name, with their plural forms beside each other.

use std::collections::{BTreeMap, BTreeSet};

use lunarlight_messageformat::Category;
use reef_model::{Catalog, Entry, Key, Locale, Message, Variant, When};

use crate::json::{self, Json, Object, Value};
use crate::{Beside, Change, Error, File, Format, Order};

/// i18next's JSON (its fourth version), nested or flat.
///
/// The names that lead to a text are its key, with a dot between them, and a
/// file in the directory of its language is a namespace, which comes before
/// them with a colon: `common:save`.
///
/// `item_one` and `item_other` are one message, `item`, with a text for each
/// plural category, and `item_ordinal_one` is one for an ordinal. A suffix is
/// only read as one beside the form for `other`, which every language has, so
/// `step_one` and `step_two` are two messages.
///
/// A context is a key of its own: `friend_male` is what i18next looks up for
/// `friend` in the context `male`, but nothing in the file tells it from
/// `clear_all` beside `clear`, and real files are full of those.
pub(crate) struct I18next;

impl Format for I18next {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let json = Json::parse(file.text)?;
        let prefix = prefix(file);
        let mut found = Vec::new();
        groups(json.root(), &mut Vec::new(), &mut found);
        let mut seen = BTreeSet::new();
        let entries = found.into_iter().map(|group| Entry {
            key: Key::new(prefix.clone() + &group.key()),
            message: Message {
                syntax: file.files.syntax,
                variants: group
                    .forms
                    .into_iter()
                    .map(|(_, when, text)| Variant { when, text })
                    .collect(),
            },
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

    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error> {
        let mut json = Json::parse(file.text)?;
        let prefix = prefix(file);
        let mut found = Vec::new();
        groups(json.root(), &mut Vec::new(), &mut found);
        let flat = found
            .iter()
            .flat_map(|group| group.path.iter().chain([&group.root]))
            .any(|name| name.contains('.'));
        // Where each message is: the names that lead to its object, its own,
        // and those of its forms.
        let mut places: BTreeMap<String, Spot> = BTreeMap::new();
        for group in found {
            let names = group.forms.iter().map(|(name, ..)| name.clone()).collect();
            places
                .entry(group.key())
                .or_insert((group.path, group.root, names));
        }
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
                    if let Some((path, _, names)) = places.remove(name) {
                        for old in &names {
                            json.remove(&within(&path, old));
                        }
                    }
                    continue;
                }
            };
            let there = places.remove(name);
            let (path, root, old) = there.unwrap_or_else(|| new_place(name, flat));
            let variants = &entry.message.variants;
            let names: Option<Vec<String>> = variants
                .iter()
                .map(|variant| named(&root, &variant.when))
                .collect();
            let names = names.ok_or_else(|| {
                refused("i18next keeps only plural forms apart; a context is a key of its own")
            })?;
            if names.is_empty() {
                return Err(refused("it has no text"));
            }
            if !read_as_written(&json, &path, &old, &names, &root, variants) {
                return Err(refused(
                    "it would be read otherwise, or change how a message beside it is read",
                ));
            }
            let mut before: Option<&String> = None;
            for (new, variant) in names.iter().zip(variants) {
                let to = within(&path, new);
                let set = if let Some(before) = before {
                    // A new form comes after the one before it.
                    json.set_after(&to, &variant.text, Some(before))
                } else {
                    let names = named_within(&path, new);
                    let spot = spot(&json, &names, &places, |there| {
                        order.beside(key, |other| there(other.as_str().strip_prefix(&prefix)?))
                    });
                    json.set_at(&to, &variant.text, spot.as_ref())
                };
                if !set {
                    return Err(refused("another message is where its name leads"));
                }
                before = Some(new);
            }
            for gone in old.iter().filter(|old| !names.contains(old)) {
                json.remove(&within(&path, gone));
            }
            places.insert(name.to_owned(), (path, root, names));
        }
        Ok(json.to_string())
    }
}

/// The names that lead to a message's object, its own name, and the names of
/// its forms.
type Spot = (Vec<String>, String, Vec<String>);

/// The forms of one message, beside each other in one object.
struct Group {
    /// The names that lead to the object.
    path: Vec<String>,
    /// Its name without the suffixes.
    root: String,
    /// Their names, when each applies, and their texts, in the file's order.
    forms: Vec<(String, Vec<When>, String)>,
}

impl Group {
    /// Its key, without the namespace.
    fn key(&self) -> String {
        let mut names: Vec<&str> = self.path.iter().map(String::as_str).collect();
        names.push(&self.root);
        names.join(".")
    }
}

/// The messages in `object`, which is at `path`, and in those within it, in the
/// file's order. A message is where its first form is.
fn groups(object: &Object<'_>, path: &mut Vec<String>, found: &mut Vec<Group>) {
    let texts = texts(object);
    // Where each message of this object is in what is found.
    let mut mine: BTreeMap<&str, usize> = BTreeMap::new();
    for (name, value) in object.members() {
        match value {
            Value::Text(_, text) => {
                let (root, when) = parse(name, &texts);
                let form = (name.to_owned(), when, text.clone());
                let group = mine.get(root).and_then(|at| found.get_mut(*at));
                if let Some(group) = group {
                    group.forms.push(form);
                } else {
                    mine.insert(root, found.len());
                    found.push(Group {
                        path: path.clone(),
                        root: root.to_owned(),
                        forms: vec![form],
                    });
                }
            }
            Value::Object(inner) | Value::Array(inner) => {
                path.push(name.to_owned());
                groups(inner, path, found);
                path.pop();
            }
            Value::Other(_) => {}
        }
    }
}

/// The names of the texts in an object.
fn texts<'o>(object: &'o Object<'_>) -> BTreeSet<&'o str> {
    let texts = object
        .members()
        .filter(|(_, value)| matches!(value, Value::Text(..)));
    texts.map(|(name, _)| name).collect()
}

/// The message a text is a form of, among the texts beside it, and when the
/// form applies.
fn parse<'n>(name: &'n str, texts: &BTreeSet<&str>) -> (&'n str, Vec<When>) {
    plural(name, texts).map_or((name, Vec::new()), |(stem, plural)| (stem, vec![plural]))
}

/// Whether `texts` has `stem` followed by `suffix`.
fn has(texts: &BTreeSet<&str>, stem: &str, suffix: &str) -> bool {
    texts.contains(format!("{stem}{suffix}").as_str())
}

/// The name a plural form is of, and its category, where the form for
/// `other` is beside it.
fn plural<'n>(name: &'n str, texts: &BTreeSet<&str>) -> Option<(&'n str, When)> {
    Category::ALL.iter().find_map(|category| {
        let category = category.name();
        let stem = name.strip_suffix(category)?.strip_suffix('_')?;
        let ordinal = stem.strip_suffix("_ordinal");
        match ordinal.filter(|ordinal| has(texts, ordinal, "_ordinal_other")) {
            Some(ordinal) => Some((ordinal, When::Ordinal(category.to_owned()))),
            None => has(texts, stem, "_other").then(|| (stem, When::Plural(category.to_owned()))),
        }
    })
}

/// The name of the form of `root` for `when`, if i18next has one.
fn named(root: &str, when: &[When]) -> Option<String> {
    let known = |category: &String| Category::named(category).is_some();
    match when {
        [] => Some(root.to_owned()),
        [When::Plural(category)] if known(category) => Some(format!("{root}_{category}")),
        [When::Ordinal(category)] if known(category) => Some(format!("{root}_ordinal_{category}")),
        _ => None,
    }
}

/// Whether, once the forms `old` of the message at `path` are `new`, each new
/// one is read as the variant it is written for, and every other text beside
/// them as it was.
fn read_as_written(
    json: &Json<'_>,
    path: &[String],
    old: &[String],
    new: &[String],
    root: &str,
    variants: &[Variant],
) -> bool {
    let mut object = Some(json.root());
    for name in path {
        object = match object.and_then(|object| object.get(name)) {
            Some(Value::Object(inner) | Value::Array(inner)) => Some(inner),
            _ => None,
        };
    }
    let before = object.map(texts).unwrap_or_default();
    let others: Vec<&str> = before
        .iter()
        .copied()
        .filter(|name| !old.iter().any(|old| old == name))
        .collect();
    let after: BTreeSet<&str> = others
        .iter()
        .copied()
        .chain(new.iter().map(String::as_str))
        .collect();
    let unique = after.len() == others.len() + new.len();
    let written = new
        .iter()
        .zip(variants)
        .all(|(name, variant)| parse(name, &after) == (root, variant.when.clone()));
    let kept = others
        .iter()
        .all(|name| parse(name, &before) == parse(name, &after));
    unique && written && kept
}

/// What the file's name puts before its keys.
fn prefix(file: &File<'_>) -> String {
    file.place
        .group()
        .map(|group| format!("{group}:"))
        .unwrap_or_default()
}

/// Where the message `name` is written that the file does not have: in the
/// objects its dots lead through, or at the root of a `flat` file.
fn new_place(name: &str, flat: bool) -> Spot {
    let (path, root) = match name.rsplit_once('.').filter(|_| !flat) {
        Some((path, root)) => (path.split('.').map(str::to_owned).collect(), root),
        None => (Vec::new(), name),
    };
    (path, root.to_owned(), Vec::new())
}

/// Where the first form of a message goes that is new at `names`: beside the
/// forms of the message `beside` finds, which it asks where each of `places`
/// is.
fn spot(
    json: &Json<'_>,
    names: &[String],
    places: &BTreeMap<String, Spot>,
    beside: impl Fn(&dyn Fn(&str) -> Option<(String, String)>) -> Option<Beside<(String, String)>>,
) -> Option<json::Spot> {
    let reach = json.reach(names)?;
    let there = |other: &str| {
        let (path, _, forms) = places.get(other)?;
        let name = |form: &String| reach.name(&named_within(path, form));
        Some((name(forms.first()?)?, name(forms.last()?)?))
    };
    Some(reach.spot(beside(&there)?.nearest()))
}

/// The names that lead to `name`, in the object at `path`, each of its own.
fn named_within(path: &[String], name: &str) -> Vec<String> {
    path.iter().cloned().chain([name.to_owned()]).collect()
}

/// The names that lead to `name`, in the object at `path`.
fn within<'p>(path: &'p [String], name: &'p str) -> Vec<&'p str> {
    path.iter().map(String::as_str).chain([name]).collect()
}
