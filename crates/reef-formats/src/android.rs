//! `android`: the `strings.xml` of an Android app.

mod escape;
mod layout;

use std::collections::BTreeMap;

use reef_model::{Catalog, Entry, Key, Locale, Message, Variant, When};

use lunarlight_messageformat::Category;
use lunarlight_xml::{Doctype, Element};

use crate::{Change, Edits, Error, File, Format, Order, xml};
use layout::Layout;

/// Android's resources: a `<string>` is a message, `<plurals>` one with a
/// variant for each plural category, and a `<string-array>` one with a variant
/// for each item, by its index.
///
/// What is not translated is not a message: a resource marked
/// `translatable="false"`, and one that stands for another, as
/// `@string/name` does. The source language is in `values/`, which the
/// catalog names as its `source`.
pub(crate) struct Android;

/// What a variant of an array's item is told by.
const INDEX: &str = "index";

/// The kinds of resource that hold texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    String,
    Plurals,
    Array,
}

impl Kind {
    fn of(name: &str) -> Option<Self> {
        match name {
            "string" => Some(Self::String),
            "plurals" => Some(Self::Plurals),
            "string-array" => Some(Self::Array),
            _ => None,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Plurals => "plurals",
            Self::Array => "string-array",
        }
    }
}

/// A resource that holds texts.
struct Resource<'d, 't> {
    element: &'d Element<'t>,
    kind: Kind,
    /// Why it is no message, if it is not.
    fixed: Option<&'static str>,
}

/// A file of resources.
struct Resources<'t> {
    text: &'t str,
    root: Element<'t>,
}

impl<'t> Resources<'t> {
    fn parse(text: &'t str) -> Result<Self, Error> {
        let root = xml::root(text, Doctype::Refused)?;
        if root.name() != "resources" {
            let what = "the root element is not `<resources>`";
            return Err(Error::at(text, root.outer().start, what));
        }
        Ok(Self { text, root })
    }

    /// Each resource that holds texts, by its name. Of two with one name, as
    /// a string kept for one `product`, the first counts.
    fn resources(&self) -> BTreeMap<&str, Resource<'_, 't>> {
        let mut resources = BTreeMap::new();
        for element in self.root.children() {
            let (Some(kind), Some(name)) = (Kind::of(element.name()), element.value("name")) else {
                continue;
            };
            let fixed = if element.value("translatable") == Some("false") {
                Some("it is marked `translatable=\"false\"`")
            } else if texts(element, kind).any(|item| escape::is_reference(self.text, item)) {
                Some("it stands for another resource")
            } else {
                None
            };
            resources.entry(name).or_insert(Resource {
                element,
                kind,
                fixed,
            });
        }
        resources
    }

    /// The texts of a resource, each with what tells it apart.
    fn variants(&self, resource: &Resource<'_, '_>) -> Vec<Variant> {
        let elements = texts(resource.element, resource.kind);
        let variant = |(at, element): (usize, &Element<'_>)| {
            let when = match resource.kind {
                Kind::String => vec![],
                Kind::Plurals => vec![When::Plural(element.value("quantity")?.to_owned())],
                Kind::Array => vec![When::Is {
                    what: INDEX.to_owned(),
                    value: at.to_string(),
                }],
            };
            Some(Variant {
                when,
                text: escape::text(self.text, element),
            })
        };
        elements.enumerate().filter_map(variant).collect()
    }
}

/// The elements that hold the texts of a resource.
fn texts<'d, 't>(
    element: &'d Element<'t>,
    kind: Kind,
) -> Box<dyn Iterator<Item = &'d Element<'t>> + 'd> {
    match kind {
        Kind::String => Box::new(std::iter::once(element)),
        Kind::Plurals => {
            // An item of a category Android does not know, or of one an item
            // before it has, is left as it is.
            let mut seen = Vec::new();
            Box::new(element.children().filter(move |item| {
                let quantity = item.value("quantity").unwrap_or_default();
                let new = item.name() == "item"
                    && Category::named(quantity).is_some()
                    && !seen.contains(&quantity);
                seen.push(quantity);
                new
            }))
        }
        Kind::Array => Box::new(element.children().filter(|item| item.name() == "item")),
    }
}

impl Format for Android {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let resources = Resources::parse(file.text)?;
        let found = resources.resources();
        let mut messages: Vec<(&Resource<'_, '_>, &str)> = found
            .iter()
            .filter(|(_, resource)| resource.fixed.is_none())
            .map(|(name, resource)| (resource, *name))
            .collect();
        messages.sort_by_key(|(resource, _)| resource.element.outer().start);
        let entries = messages.into_iter().filter_map(|(resource, name)| {
            let variants = resources.variants(resource);
            (!variants.is_empty()).then(|| Entry {
                key: Key::new(name),
                message: Message {
                    syntax: file.files.syntax,
                    variants,
                },
                description: None,
                state: None,
                references: Vec::new(),
            })
        });
        Ok(vec![Catalog {
            path: file.place.path.clone(),
            locale: file.place.locale.clone(),
            namespace: None,
            entries: entries.collect(),
        }])
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n</resources>\n".to_owned()
    }

    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error> {
        let resources = Resources::parse(file.text)?;
        let found = resources.resources();
        // What each key is to be once every change is made, in the order the
        // keys first come.
        let mut keys: Vec<&Key> = Vec::new();
        let mut wanted: BTreeMap<&Key, Option<&Entry>> = BTreeMap::new();
        for change in changes {
            let (locale, key, entry) = match change {
                Change::Put { locale, entry } => (locale, &entry.key, Some(entry)),
                Change::Remove { locale, key } => (locale, key, None),
            };
            if *locale != file.place.locale {
                return Err(refused(key, "it belongs in another file"));
            }
            match (found.get(key.as_str()).and_then(|found| found.fixed), entry) {
                (Some(why), Some(_)) => return Err(refused(key, why)),
                (Some(_), None) => continue,
                (None, _) => {}
            }
            if wanted.insert(key, entry).is_none() {
                keys.push(key);
            }
        }
        let layout = Layout::of(&resources);
        let mut edits = Edits::default();
        let mut added = String::new();
        for key in keys {
            let resource = found.get(key.as_str());
            match (resource, wanted.get(key).copied().flatten()) {
                (Some(resource), None) => {
                    edits.replace(layout.line(resource.element.outer()), "");
                }
                (Some(resource), Some(entry)) => {
                    layout.update(resource, &wanted_texts(entry)?, &mut edits)?;
                }
                (None, Some(entry)) => {
                    let texts = wanted_texts(entry)?;
                    if !is_name(key.as_str()) {
                        return Err(refused(key, "Android does not allow that name"));
                    }
                    let open = layout.open(texts.kind, key.as_str());
                    let element = layout.element(&open, &texts, &layout.indent)?;
                    // One that is taken out is not there to be beside.
                    let gone = |other: &Key| wanted.get(other).is_some_and(Option::is_none);
                    let there = |other: &Key| {
                        let resource = found.get(other.as_str());
                        resource.filter(|_| !gone(other))
                    };
                    if let Some(beside) = order.beside(key, there) {
                        layout.put(&element, &beside, &mut edits);
                    } else {
                        added.push_str(&layout.nl);
                        added.push_str(&layout.indent);
                        added.push_str(&element);
                    }
                }
                (None, None) => {}
            }
        }
        if !added.is_empty() {
            layout.add(&added, &mut edits);
        }
        Ok(edits.apply(file.text))
    }
}

/// The texts an entry asks for, by what tells them apart.
struct Texts<'e> {
    key: &'e Key,
    kind: Kind,
    /// Each text, after its plural category where it has one.
    each: Vec<(Option<&'e str>, &'e str)>,
}

fn wanted_texts(entry: &Entry) -> Result<Texts<'_>, Error> {
    let key = &entry.key;
    let variants = &entry.message.variants;
    let refuse = |why: &str| Err(refused(key, why));
    let kind = match variants.first().map(|variant| variant.when.as_slice()) {
        None => return refuse("a message needs a text"),
        Some([]) if variants.len() == 1 => Kind::String,
        Some([When::Plural(_)]) => Kind::Plurals,
        Some([When::Is { what, .. }]) if what == INDEX => Kind::Array,
        Some(_) => return refuse("Android keeps only plurals and the items of an array apart"),
    };
    let mut texts = Vec::new();
    for (at, variant) in variants.iter().enumerate() {
        let quantity = match (kind, variant.when.as_slice()) {
            (Kind::String, _) => None,
            (Kind::Plurals, [When::Plural(category)]) if Category::named(category).is_some() => {
                if texts
                    .iter()
                    .any(|(quantity, _)| *quantity == Some(category.as_str()))
                {
                    return refuse("it has two texts for one plural category");
                }
                Some(category.as_str())
            }
            (Kind::Array, [When::Is { what, value }])
                if what == INDEX && *value == at.to_string() =>
            {
                None
            }
            (Kind::Plurals, _) => {
                return refuse("each text of a plural needs one of CLDR's categories");
            }
            (Kind::Array, _) => {
                return refuse("the items of an array are counted from 0, in order");
            }
        };
        texts.push((quantity, variant.text.as_str()));
    }
    Ok(Texts {
        key,
        kind,
        each: texts,
    })
}

/// Whether Android allows `name` as a resource's name.
fn is_name(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '.'))
}

fn refused(key: &Key, why: &str) -> Error {
    Error::Refused {
        key: key.clone(),
        why: why.to_owned(),
    }
}
