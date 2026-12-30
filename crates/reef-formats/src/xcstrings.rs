//! `xcstrings`: Apple's String Catalogs, which hold every language in one
//! file.

use std::collections::BTreeMap;

use reef_model::{Catalog, Entry, Key, Locale, Message, State, Variant, When};

use crate::json::{Json, Object, Value};
use crate::{Change, Error, File, Format, Order};

/// A String Catalog: JSON, as Xcode writes it.
///
/// Each language of the file is a catalog. A text that varies by plural or by
/// device has a variant for each, and one in a substitution, which
/// `%#@name@` puts in the text, is told by [`SUBSTITUTION`] too. The comment
/// of a key is the description of each of its messages, and the state of a
/// language's text is its state: `new` is [`State::MISSING`], `stale` is
/// [`State::OUTDATED`], and any other is its own.
///
/// A key without a text in the source language has none in its catalog,
/// though Xcode shows the key itself in its place. A key that is not to be
/// translated is no message.
pub(crate) struct Xcstrings;

/// What tells the variants of a substitution, whose value is its name.
pub(crate) const SUBSTITUTION: &str = "substitution";

/// One text of a language, where it is and what state it is in.
struct Unit<'j> {
    /// The names that lead from the language to its `stringUnit`.
    path: Vec<String>,
    when: Vec<When>,
    text: &'j str,
    state: Option<&'j str>,
}

impl Format for Xcstrings {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let json = Json::parse(file.text)?;
        let root = json.root();
        let source = match root.get("sourceLanguage") {
            Some(Value::Text(_, language)) => locale(file.text, language)?,
            _ => file.place.locale.clone(),
        };
        let mut catalogs: BTreeMap<Locale, Vec<Entry>> = BTreeMap::new();
        catalogs.insert(source.clone(), Vec::new());
        for (key, string) in strings(root) {
            let description = text(string.get("comment")).map(str::to_owned);
            for (language, localization) in localizations(string) {
                let units = units(localization);
                if units.is_empty() {
                    continue;
                }
                let state = units.iter().find_map(|unit| unit.state);
                let variants = units.into_iter().map(|unit| Variant {
                    when: unit.when,
                    text: unit.text.to_owned(),
                });
                let entry = Entry {
                    key: Key::new(key),
                    message: Message {
                        syntax: file.files.syntax,
                        variants: variants.collect(),
                    },
                    description: description.clone(),
                    state: state.map(read_state),
                    references: Vec::new(),
                };
                let locale = locale(file.text, language)?;
                catalogs.entry(locale).or_default().push(entry);
            }
        }
        let mut found = Vec::new();
        // The source language first, and the others in order, which no
        // change moves.
        let source_entries = catalogs.remove(&source).unwrap_or_default();
        for (locale, entries) in std::iter::once((source, source_entries)).chain(catalogs) {
            found.push(Catalog {
                path: file.place.path.clone(),
                locale,
                namespace: None,
                entries,
            });
        }
        Ok(found)
    }

    fn empty(&self, source: &Locale, _: &Locale) -> String {
        format!(
            "{{\n  \"sourceLanguage\" : \"{source}\",\n  \"strings\" : {{\n\n  }},\n  \"version\" : \"1.0\"\n}}\n"
        )
    }

    fn write_in(&self, file: &File<'_>, changes: &[Change], _: Order<'_>) -> Result<String, Error> {
        let mut json = Json::parse(file.text)?;
        json.keep_sorted();
        for change in changes {
            match change {
                Change::Put { locale, entry } => put(&mut json, locale, entry)?,
                Change::Remove { locale, key } => remove(&mut json, locale, key),
            }
        }
        Ok(json.to_string())
    }
}

/// The keys of the file that are messages, with what they hold.
fn strings<'j, 't>(root: &'j Object<'t>) -> impl Iterator<Item = (&'j str, &'j Object<'t>)> {
    let strings = match root.get("strings") {
        Some(Value::Object(strings)) => Some(strings),
        _ => None,
    };
    strings
        .into_iter()
        .flat_map(Object::members)
        .filter_map(|(key, string)| match string {
            Value::Object(string) if !is_fixed(string) => Some((key, string)),
            _ => None,
        })
}

/// Whether a key is not to be translated.
fn is_fixed(string: &Object<'_>) -> bool {
    matches!(string.get("shouldTranslate"), Some(Value::Other("false")))
}

/// The languages a key has, by the name the file gives each.
fn localizations<'j, 't>(
    string: &'j Object<'t>,
) -> impl Iterator<Item = (&'j str, &'j Object<'t>)> {
    let localizations = match string.get("localizations") {
        Some(Value::Object(localizations)) => Some(localizations),
        _ => None,
    };
    localizations
        .into_iter()
        .flat_map(Object::members)
        .filter_map(|(language, localization)| match localization {
            Value::Object(localization) => Some((language, localization)),
            _ => None,
        })
}

/// The texts of one language of a key, in the file's order.
fn units<'j>(localization: &'j Object<'_>) -> Vec<Unit<'j>> {
    let mut units = Vec::new();
    add_units(localization, &mut Vec::new(), &mut Vec::new(), &mut units);
    units
}

fn add_units<'j>(
    node: &'j Object<'_>,
    path: &mut Vec<String>,
    when: &mut Vec<When>,
    units: &mut Vec<Unit<'j>>,
) {
    for (name, value) in node.members() {
        let Value::Object(inner) = value else {
            continue;
        };
        match name {
            "stringUnit" => {
                if let Some(value) = text(inner.get("value")) {
                    let mut path = path.clone();
                    path.push(name.to_owned());
                    units.push(Unit {
                        path,
                        when: when.clone(),
                        text: value,
                        state: text(inner.get("state")),
                    });
                }
            }
            "variations" => {
                for (kind, cases) in inner.members() {
                    let Value::Object(cases) = cases else {
                        continue;
                    };
                    for (case, node) in cases.members() {
                        let Value::Object(node) = node else {
                            continue;
                        };
                        path.extend([name, kind, case].map(str::to_owned));
                        when.push(match kind {
                            "plural" => When::Plural(case.to_owned()),
                            _ => When::Is {
                                what: kind.to_owned(),
                                value: case.to_owned(),
                            },
                        });
                        add_units(node, path, when, units);
                        path.truncate(path.len() - 3);
                        when.pop();
                    }
                }
            }
            "substitutions" => {
                for (substitution, node) in inner.members() {
                    let Value::Object(node) = node else {
                        continue;
                    };
                    path.extend([name, substitution].map(str::to_owned));
                    when.push(When::Is {
                        what: SUBSTITUTION.to_owned(),
                        value: substitution.to_owned(),
                    });
                    add_units(node, path, when, units);
                    path.truncate(path.len() - 2);
                    when.pop();
                }
            }
            _ => {}
        }
    }
}

fn text<'j>(value: Option<&'j Value<'_>>) -> Option<&'j str> {
    match value {
        Some(Value::Text(_, text)) => Some(text),
        _ => None,
    }
}

/// The language a file names `language`.
fn locale(text: &str, language: &str) -> Result<Locale, Error> {
    language.parse().map_err(|_| {
        let at = text.find(&format!("\"{language}\"")).unwrap_or_default();
        Error::at(text, at, format!("`{language}` is not a language"))
    })
}

fn read_state(state: &str) -> State {
    State::new(match state {
        "new" => State::MISSING,
        "stale" => State::OUTDATED,
        other => other,
    })
}

fn written_state(state: &State) -> &str {
    match state.as_str() {
        State::MISSING => "new",
        State::OUTDATED => "stale",
        other => other,
    }
}

/// What the file holds for a key, read before it is changed.
struct Found {
    /// Whether the key is there.
    there: bool,
    fixed: bool,
    commented: bool,
    /// The name of the language in the file.
    language: String,
    /// Where each text of the language is, with its state.
    units: Vec<(Vec<String>, Option<String>)>,
    /// The substitutions the language has.
    substitutions: Vec<String>,
}

impl Found {
    fn of(json: &Json<'_>, key: &str, locale: &Locale) -> Self {
        let root = json.root();
        let string = match root.get("strings") {
            Some(Value::Object(strings)) => match strings.get(key) {
                Some(Value::Object(string)) => Some(string),
                _ => None,
            },
            _ => None,
        };
        let localization = string.and_then(|string| {
            localizations(string)
                .find(|(language, _)| language.parse().ok().as_ref() == Some(locale))
        });
        let units = localization
            .map(|(_, localization)| units(localization))
            .unwrap_or_default();
        let substitutions =
            match localization.and_then(|(_, localization)| localization.get("substitutions")) {
                Some(Value::Object(substitutions)) => substitutions
                    .members()
                    .map(|(name, _)| name.to_owned())
                    .collect(),
                _ => Vec::new(),
            };
        Self {
            there: string.is_some(),
            fixed: string.is_some_and(is_fixed),
            commented: string.is_some_and(|string| text(string.get("comment")).is_some()),
            language: localization
                .map_or_else(|| locale.to_string(), |(language, _)| language.to_owned()),
            units: units
                .into_iter()
                .map(|unit| (unit.path, unit.state.map(str::to_owned)))
                .collect(),
            substitutions,
        }
    }
}

fn put(json: &mut Json<'_>, locale: &Locale, entry: &Entry) -> Result<(), Error> {
    let key = entry.key.as_str();
    let refused = |why: &str| Error::Refused {
        key: entry.key.clone(),
        why: why.to_owned(),
    };
    let found = Found::of(json, key, locale);
    if found.fixed {
        return Err(refused("it is marked not to be translated"));
    }
    let mut wanted: Vec<(Vec<String>, &str)> = Vec::new();
    for variant in &entry.message.variants {
        let mut path = Vec::new();
        for when in &variant.when {
            match when {
                When::Plural(category) => path.extend(["variations", "plural", category]),
                When::Is { what, value } if what == SUBSTITUTION => {
                    if !found.substitutions.contains(value) {
                        return Err(refused(
                            "a new substitution needs the number and format of its argument",
                        ));
                    }
                    path.extend(["substitutions", value]);
                }
                When::Is { what, value } if what != "plural" => {
                    path.extend(["variations", what, value]);
                }
                _ => return Err(refused("a String Catalog has no place for its variants")),
            }
        }
        path.push("stringUnit");
        let path: Vec<String> = path.into_iter().map(str::to_owned).collect();
        if wanted.iter().any(|(there, _)| *there == path) {
            return Err(refused("two of its texts are for the same case"));
        }
        wanted.push((path, &variant.text));
    }
    if wanted.is_empty() {
        return Err(refused("a message needs a text"));
    }
    let base = ["strings", key, "localizations", found.language.as_str()];
    // The names that lead to what is `last` in the unit at `path`, or to the
    // unit itself.
    let at = |path: &[String], last: Option<&str>| -> Vec<String> {
        let names = base.iter().copied().chain(path.iter().map(String::as_str));
        names.chain(last).map(str::to_owned).collect()
    };
    let mut set = |path: Vec<String>, text: &str| {
        let names: Vec<&str> = path.iter().map(String::as_str).collect();
        if json.set(&names, text) {
            Ok(())
        } else {
            Err(refused("something else is where its text goes"))
        }
    };
    // Xcode puts the comment of a key before its languages.
    if let (false, Some(description)) = (found.there, &entry.description) {
        set(
            vec!["strings".to_owned(), key.to_owned(), "comment".to_owned()],
            description,
        )?;
    }
    let state = entry.state.as_ref().map(written_state);
    let was = found.units.iter().find_map(|(_, state)| state.as_deref());
    for (path, text) in &wanted {
        let there = found.units.iter().any(|(unit, _)| unit == path);
        if let Some(state) = state.filter(|state| !there || Some(*state) != was) {
            set(at(path, Some("state")), state)?;
        }
        set(at(path, Some("value")), text)?;
    }
    for (path, _) in &found.units {
        if !wanted.iter().any(|(unit, _)| unit == path) {
            let gone = at(path, None);
            json.remove(&gone.iter().map(String::as_str).collect::<Vec<_>>());
        }
    }
    let comment = ["strings", key, "comment"];
    match &entry.description {
        Some(description) => {
            if !json.set(&comment, description) {
                return Err(refused("something else is where its comment goes"));
            }
        }
        None if found.commented => json.remove(&comment),
        None => {}
    }
    Ok(())
}

fn remove(json: &mut Json<'_>, locale: &Locale, key: &Key) {
    let key = key.as_str();
    let found = Found::of(json, key, locale);
    if found.fixed || found.units.is_empty() {
        return;
    }
    json.remove(&["strings", key, "localizations", &found.language]);
    // A key that no language has is gone.
    if !has_languages(json, key) {
        json.remove(&["strings", key]);
    }
}

/// Whether any language has the key.
fn has_languages(json: &Json<'_>, key: &str) -> bool {
    let Some(Value::Object(strings)) = json.root().get("strings") else {
        return false;
    };
    let Some(Value::Object(string)) = strings.get(key) else {
        return false;
    };
    localizations(string).next().is_some()
}
