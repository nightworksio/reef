//! `xliff`: XLIFF 1.2 and 2, which hold a source text and its translation.
//!
//! A unit's key is its `resname` in 1.2 and its `name` in 2, or its `id`
//! where it has none. A file in another language than the source is two
//! catalogs: the source texts and their translations. A unit's notes are its
//! description, and its target's state, in 1.2, or its segment's, in 2, is its
//! state.

mod write;

use std::collections::BTreeSet;

use reef_model::{Catalog, Entry, Key, Locale, Message, StateMap};

use crate::pieces::Pieces;
use crate::xml::{self, Element};
use crate::{Change, Error, File, Format};

/// XLIFF 1.2 and 2.
pub(crate) struct Xliff;

/// The version of a file, which names its elements and its states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Version {
    /// 1.0, 1.1 and 1.2.
    One,
    /// 2.0, 2.1 and 2.2.
    Two,
}

/// The states of a 1.2 target, each with the states of 2 that come nearest.
const ONE: [&str; 10] = [
    "new",
    "needs-translation",
    "needs-adaptation",
    "needs-l10n",
    "needs-review-translation",
    "needs-review-adaptation",
    "needs-review-l10n",
    "translated",
    "signed-off",
    "final",
];
const TWO: [&str; 4] = ["initial", "translated", "reviewed", "final"];

/// The elements within a text that are markup, and not text: XLIFF's inline
/// codes and annotations.
const INLINE: [&str; 16] = [
    "g", "x", "bx", "ex", "bpt", "ept", "ph", "it", "sub", "mrk", "cp", "pc", "sc", "ec", "sm",
    "em",
];

/// How XLIFF's states are mapped to the workflow's, unless a catalog says.
///
/// 2's four states follow the `standard` preset one for one. 1.2's are read
/// as the one of those they are nearest to, and each workflow state is
/// written as 1.2's state or as 2's, whichever the file has.
pub(crate) fn states() -> StateMap {
    StateMap::of(
        &[
            ("new", "missing"),
            ("needs-translation", "missing"),
            ("needs-adaptation", "missing"),
            ("needs-l10n", "missing"),
            ("initial", "missing"),
            ("needs-review-translation", "machine"),
            ("needs-review-adaptation", "machine"),
            ("needs-review-l10n", "machine"),
            ("translated", "machine"),
            ("signed-off", "reviewed"),
            ("reviewed", "reviewed"),
            ("final", "approved"),
        ],
        &[
            ("missing", &["needs-translation", "initial"]),
            ("outdated", &["needs-review-translation", "initial"]),
            ("machine", &["translated"]),
            ("reviewed", &["signed-off", "reviewed"]),
            ("reviewed-twice", &["signed-off", "reviewed"]),
            ("approved", &["final"]),
            ("done", &["final"]),
        ],
    )
}

impl Format for Xliff {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let document = Document::parse(file.text)?;
        let states = file.files.states.clone().unwrap_or_else(states);
        let both = file.place.locale.canonical() != file.source.canonical();
        let catalog = |locale: &Locale, entries| Catalog {
            path: file.place.path.clone(),
            locale: locale.clone(),
            namespace: None,
            entries,
        };
        let mut catalogs = vec![catalog(file.source, document.entries(file, None))];
        if both {
            let target = document.entries(file, Some(&states));
            catalogs.push(catalog(&file.place.locale, target));
        }
        Ok(catalogs)
    }

    fn empty(&self, source: &Locale, locale: &Locale) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  \
             <file source-language=\"{source}\" target-language=\"{locale}\" \
             datatype=\"plaintext\" original=\"file.ext\">\n    <body>\n    </body>\n  </file>\n\
             </xliff>\n"
        )
    }

    fn states(&self) -> Option<StateMap> {
        Some(states())
    }

    fn write(&self, file: &File<'_>, changes: &[Change]) -> Result<String, Error> {
        let mut text = file.text.to_owned();
        let mut left = changes;
        loop {
            // The file is read again only after a change that changed it.
            let document = Document::parse(&text)?;
            let mut written = None;
            while let Some((change, rest)) = left.split_first() {
                left = rest;
                written = write::change(file, &document, change)?;
                if written.is_some() {
                    break;
                }
            }
            match written {
                Some(new) => text = new,
                None => return Ok(text),
            }
        }
    }
}

/// A file, and the units in it.
struct Document<'t> {
    text: &'t str,
    version: Version,
    root: Element,
}

/// One unit, and where its parts are.
struct Unit<'e> {
    element: &'e Element,
    /// The element it is in.
    parent: &'e Element,
    key: String,
    /// Its segments in 2, each with its source and its target. In 1.2 it is
    /// its own segment.
    segments: Vec<Segment<'e>>,
    /// The element its notes are in: itself in 1.2, and `notes` in 2.
    notes: Option<&'e Element>,
}

/// A segment of a unit.
struct Segment<'e> {
    element: &'e Element,
    source: Option<&'e Element>,
    target: Option<&'e Element>,
}

impl<'t> Document<'t> {
    fn parse(text: &'t str) -> Result<Self, Error> {
        let root = xml::parse(text)?;
        let wrong = |what: &str| Error::at(text, root.start.start, what);
        if root.local(text) != "xliff" {
            return Err(wrong("the root is not `xliff`"));
        }
        let version = match root.value(text, "version") {
            Some("1.0" | "1.1" | "1.2") => Version::One,
            Some("2.0" | "2.1" | "2.2") => Version::Two,
            Some(version) => return Err(wrong(&format!("XLIFF {version} is not read"))),
            None => return Err(wrong("the file does not say its XLIFF version")),
        };
        Ok(Self {
            text,
            version,
            root,
        })
    }

    /// Every unit, in the file's order.
    fn units(&self) -> Vec<Unit<'_>> {
        let text = self.text;
        let (unit, containers): (&str, &[&str]) = match self.version {
            Version::One => ("trans-unit", &["file", "body", "group"]),
            Version::Two => ("unit", &["file", "group"]),
        };
        let mut units = Vec::new();
        // An element and the one it is in, the next to look at last.
        let mut next: Vec<(&Element, &Element)> = self
            .root
            .children
            .iter()
            .rev()
            .map(|child| (child, &self.root))
            .collect();
        while let Some((element, parent)) = next.pop() {
            let name = element.local(text);
            if name == unit {
                units.extend(self.unit(element, parent));
            } else if containers.contains(&name) {
                next.extend(element.children.iter().rev().map(|child| (child, element)));
            }
        }
        units
    }

    fn unit<'e>(&self, element: &'e Element, parent: &'e Element) -> Option<Unit<'e>> {
        let text = self.text;
        let (name, segments, notes) = match self.version {
            Version::One => ("resname", vec![element], Some(element)),
            Version::Two => (
                "name",
                element
                    .children
                    .iter()
                    .filter(|child| ["segment", "ignorable"].contains(&child.local(text)))
                    .collect(),
                element.child(text, "notes"),
            ),
        };
        let key = element.value(text, name).or(element.value(text, "id"))?;
        Some(Unit {
            element,
            parent,
            key: key.to_owned(),
            segments: segments
                .into_iter()
                .map(|segment| Segment {
                    element: segment,
                    source: segment.child(text, "source"),
                    target: segment.child(text, "target"),
                })
                .collect(),
            notes,
        })
    }

    /// The entries of the source texts, or of the translations with `states`.
    fn entries(&self, file: &File<'_>, states: Option<&StateMap>) -> Vec<Entry> {
        let mut seen = BTreeSet::new();
        let mut entries = Vec::new();
        for unit in self.units() {
            let pieces = match states {
                None => self.sources(&unit),
                Some(_) => self.targets(&unit),
            };
            let said: String = pieces
                .pieces
                .iter()
                .map(|piece| piece.text.as_str())
                .collect();
            // A key's first unit is its unit, whether it says anything or not.
            if !seen.insert(unit.key.clone()) || said.is_empty() {
                continue;
            }
            let state = states.and_then(|states| states.read(self.state(&unit)?).cloned());
            entries.push(Entry {
                key: Key::new(&unit.key),
                message: Message::new(file.files.syntax, said),
                description: self.description(&unit),
                state,
                references: Vec::new(),
            });
        }
        entries
    }

    fn sources(&self, unit: &Unit<'_>) -> Pieces {
        self.pieces(unit.segments.iter().map(|segment| segment.source))
    }

    fn targets(&self, unit: &Unit<'_>) -> Pieces {
        self.pieces(unit.segments.iter().map(|segment| segment.target))
    }

    /// The text of one element of each segment, each segment a place.
    fn pieces<'e>(&self, elements: impl Iterator<Item = Option<&'e Element>>) -> Pieces {
        let mut pieces = Pieces::default();
        for (place, element) in elements.enumerate() {
            let Some(element) = element else { continue };
            if pieces.pieces.is_empty() {
                pieces.empty = element.inner().start;
            }
            pieces.pieces.extend(element.pieces(self.text, place));
        }
        pieces
    }

    /// The state of its translation, as the file writes it.
    fn state<'u>(&self, unit: &'u Unit<'_>) -> Option<&'u str> {
        let first = unit.segments.first()?;
        let element = match self.version {
            Version::One => first.target?,
            Version::Two => first.element,
        };
        element.value(self.text, "state")
    }

    /// Its notes, as `note` elements.
    fn notes<'e>(&self, unit: &Unit<'e>) -> Vec<&'e Element> {
        let text = self.text;
        unit.notes
            .map(|notes| {
                notes
                    .children
                    .iter()
                    .filter(|child| child.local(text) == "note")
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What its notes say, a line apart.
    fn description(&self, unit: &Unit<'_>) -> Option<String> {
        let notes: Vec<String> = self
            .notes(unit)
            .into_iter()
            .map(|note| {
                note.pieces(self.text, 0)
                    .into_iter()
                    .map(|piece| piece.text)
                    .collect()
            })
            .collect();
        (!notes.is_empty()).then(|| notes.join("\n"))
    }

    /// Whether `state` is one the file's version has.
    fn knows(&self, state: &str) -> bool {
        match self.version {
            Version::One => ONE.contains(&state) || state.starts_with("x-"),
            Version::Two => TWO.contains(&state),
        }
    }
}

/// Whether `tag` is inline markup, and not text.
fn inline(tag: &str) -> bool {
    let name = tag
        .trim_start_matches('<')
        .trim_start_matches('/')
        .split(|char: char| char.is_whitespace() || char == '/' || char == '>')
        .next()
        .unwrap_or_default();
    let local = name.rsplit(':').next().unwrap_or(name);
    INLINE.contains(&local)
}
