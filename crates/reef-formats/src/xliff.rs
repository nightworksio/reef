//! `xliff`: XLIFF 1.2 and 2, which hold a source text and its translation.
//!
//! A unit's key is its `resname` in 1.2 and its `name` in 2, or its `id`
//! where it has none. A file in another language than the source is two
//! catalogs: the source texts and their translations. A unit's notes are its
//! description, and its target's state, in 1.2, or its segment's, in 2, is its
//! state.

mod write;

use std::collections::BTreeSet;
use std::ops::Range;

use lunarlight_xml::{Element, Node, Options};
use reef_model::{Catalog, Entry, Key, Locale, Message, StateMap};

use crate::pieces::{Piece, Pieces};
use crate::{Change, Error, File, Format};

/// The most elements open within each other, the root counted as one and an
/// empty element as one more than its parent. An element owns the ones in it,
/// so letting one go goes one call deeper for each, and a file nested without
/// end would overflow the stack.
const DEEPEST: usize = 129;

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
    root: Element<'t>,
}

/// One unit, and where its parts are.
struct Unit<'e> {
    element: &'e Element<'e>,
    /// The element it is in.
    parent: &'e Element<'e>,
    key: String,
    /// Its segments in 2, each with its source and its target. In 1.2 it is
    /// its own segment.
    segments: Vec<Segment<'e>>,
    /// The element its notes are in: itself in 1.2, and `notes` in 2.
    notes: Option<&'e Element<'e>>,
}

impl<'e> Unit<'e> {
    /// Its notes, as `note` elements.
    fn notes(&self) -> Vec<&'e Element<'e>> {
        self.notes
            .map(|notes| notes.children_named("note").collect())
            .unwrap_or_default()
    }
}

/// A segment of a unit.
struct Segment<'e> {
    element: &'e Element<'e>,
    source: Option<&'e Element<'e>>,
    target: Option<&'e Element<'e>>,
}

impl<'t> Document<'t> {
    fn parse(text: &'t str) -> Result<Self, Error> {
        let root = lunarlight_xml::parse(text, Options::new(DEEPEST))
            .map_err(|error| Error::Syntax {
                line: error.line(),
                what: error.kind().to_string(),
            })?
            .into_root();
        let wrong = |what: &str| Error::at(text, root.start_tag().start, what);
        if root.local() != "xliff" {
            return Err(wrong("the root is not `xliff`"));
        }
        let version = match root.value("version") {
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
        let (unit, containers): (&str, &[&str]) = match self.version {
            Version::One => ("trans-unit", &["file", "body", "group"]),
            Version::Two => ("unit", &["file", "group"]),
        };
        let mut units = Vec::new();
        // An element and the one it is in, the next to look at last.
        let mut next: Vec<(&Element<'_>, &Element<'_>)> = Vec::new();
        let within = |element| {
            let children: Vec<_> = Element::children(element).collect();
            children
                .into_iter()
                .rev()
                .map(move |child| (child, element))
        };
        next.extend(within(&self.root));
        while let Some((element, parent)) = next.pop() {
            let name = element.local();
            if name == unit {
                units.extend(self.unit(element, parent));
            } else if containers.contains(&name) {
                next.extend(within(element));
            }
        }
        units
    }

    fn unit<'e>(&self, element: &'e Element<'e>, parent: &'e Element<'e>) -> Option<Unit<'e>> {
        let (name, segments, notes) = match self.version {
            Version::One => ("resname", vec![element], Some(element)),
            Version::Two => (
                "name",
                element
                    .children()
                    .filter(|child| ["segment", "ignorable"].contains(&child.local()))
                    .collect(),
                element.child("notes"),
            ),
        };
        let key = element.value(name).or(element.value("id"))?;
        Some(Unit {
            element,
            parent,
            key: key.to_owned(),
            segments: segments
                .into_iter()
                .map(|segment| Segment {
                    element: segment,
                    source: segment.child("source"),
                    target: segment.child("target"),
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
    fn pieces<'e>(&self, elements: impl Iterator<Item = Option<&'e Element<'e>>>) -> Pieces {
        let mut pieces = Pieces::default();
        for (place, element) in elements.enumerate() {
            let Some(element) = element else { continue };
            if pieces.pieces.is_empty() {
                pieces.empty = element.inner().start;
            }
            pieces.pieces.extend(self.within(element, place));
        }
        pieces
    }

    /// The pieces of what is between the tags of `element`, in `place`: each
    /// character of its text and of its CDATA, and each tag, comment and
    /// instruction within it as it is written.
    fn within(&self, element: &Element<'_>, place: usize) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut push = |at: Range<usize>, said: String| {
            pieces.push(Piece {
                at,
                text: said,
                place,
            });
        };
        for part in Walk::new(element) {
            let at = match part {
                Part::Node(Node::Text(text) | Node::CData(text)) => {
                    for (at, char) in text.chars() {
                        push(at, char.to_string());
                    }
                    continue;
                }
                Part::Node(Node::Element(inner)) => inner.start_tag(),
                Part::Node(node) => node.outer(),
                Part::End(end) => end,
            };
            let said = self.text.get(at.clone()).unwrap_or_default().to_owned();
            push(at, said);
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
        element.value("state")
    }

    /// What its notes say, a line apart.
    fn description(&self, unit: &Unit<'_>) -> Option<String> {
        let notes: Vec<String> = unit
            .notes()
            .into_iter()
            .map(|note| {
                self.within(note, 0)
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

/// A part of an element's content, as its pieces are read.
enum Part<'n, 't> {
    /// A node. The parts of an element follow it.
    Node(&'n Node<'t>),
    /// The end tag of an element whose parts went before it.
    End(Range<usize>),
}

/// The parts within an element, in the order they are written. It keeps its
/// own list, so a deep element takes no more stack than a shallow one.
struct Walk<'n, 't> {
    /// What is still to come, the next last.
    next: Vec<Part<'n, 't>>,
}

impl<'n, 't> Walk<'n, 't> {
    fn new(element: &'n Element<'t>) -> Self {
        Self {
            next: element.content().iter().rev().map(Part::Node).collect(),
        }
    }
}

impl<'n, 't> Iterator for Walk<'n, 't> {
    type Item = Part<'n, 't>;

    fn next(&mut self) -> Option<Self::Item> {
        let part = self.next.pop()?;
        if let Part::Node(Node::Element(inner)) = part {
            self.next.extend(inner.end_tag().map(Part::End));
            self.next
                .extend(inner.content().iter().rev().map(Part::Node));
        }
        Some(part)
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
