//! How a change is written into an XLIFF file.

use std::ops::Range;

use lunarlight_xml::{Element, LineEnd, Node, Quote};
use reef_model::{Entry, Message, StateMap};

use super::{Document, Part, Unit, Version, Walk};
use crate::pieces::{Pieces, Replace};
use crate::{Beside, Change, Edits, Error, File, Order};

/// The text of `document` with `change` made, or none when it changes nothing.
/// A new unit goes where `order` says.
pub(super) fn change(
    file: &File<'_>,
    document: &Document<'_>,
    change: &Change,
    order: Order<'_>,
) -> Result<Option<String>, Error> {
    let (locale, key) = match change {
        Change::Put { locale, entry } => (locale, &entry.key),
        Change::Remove { locale, key } => (locale, key),
    };
    let refused = |why: &str| Error::Refused {
        key: key.clone(),
        why: why.to_owned(),
    };
    let canonical = locale.canonical();
    let alone = file.place.locale.canonical() == file.source.canonical();
    let source = canonical == file.source.canonical();
    if !source && (alone || canonical != file.place.locale.canonical()) {
        return Err(refused("it belongs in another file"));
    }
    let text = document.text;
    let units = document.units();
    let unit = units.iter().find(|unit| unit.key == key.as_str());
    let states = file.files.states.clone().unwrap_or_else(super::states);
    let mut write = Write {
        document,
        text,
        edits: Edits::default(),
        changed: false,
        line: if text.contains("\r\n") {
            LineEnd::CrLf
        } else {
            LineEnd::Lf
        },
    };
    let done = match (change, unit) {
        (Change::Remove { .. }, None) => Ok(()),
        (Change::Remove { .. }, Some(unit)) if source => {
            write.remove_source(unit, alone);
            Ok(())
        }
        (Change::Remove { .. }, Some(unit)) => {
            write.remove_target(unit);
            Ok(())
        }
        (Change::Put { entry, .. }, Some(unit)) if source => write.put_source(unit, entry),
        (Change::Put { entry, .. }, Some(unit)) => write.put_target(unit, entry, &states),
        (Change::Put { entry, .. }, None) if source => write.insert(&units, entry, order),
        (Change::Put { .. }, None) => Err("put its source first".to_owned()),
    };
    done.map_err(|why| refused(&why))?;
    Ok(write.changed.then(|| write.edits.apply(text)))
}

/// The changes to one file.
struct Write<'d> {
    document: &'d Document<'d>,
    text: &'d str,
    edits: Edits,
    /// Whether there is any edit.
    changed: bool,
    /// What ends a line.
    line: LineEnd,
}

impl Write<'_> {
    fn edit(&mut self, range: Range<usize>, text: impl Into<String>) {
        self.changed = true;
        self.edits.replace(range, text);
    }

    /// `text` as the file writes text.
    fn escape(&self, text: &str) -> Result<String, String> {
        let greater = self.text.contains("&gt;");
        escape::text(text, self.line, greater)
    }

    /// The space before `child` in `parent`, where there is only space.
    fn gap(&self, parent: &Element<'_>, child: &Element<'_>) -> Range<usize> {
        let start = child.outer().start;
        let before = parent
            .children()
            .take_while(|other| other.outer().start < start)
            .last()
            .map_or(parent.start_tag().end, |before| before.outer().end);
        let between = self.text.get(before..start).unwrap_or_default();
        if between.trim().is_empty() {
            before..start
        } else {
            start..start
        }
    }

    fn space(&self, parent: &Element<'_>, child: &Element<'_>) -> String {
        let gap = self.gap(parent, child);
        self.text.get(gap).unwrap_or_default().to_owned()
    }

    /// Takes `child` out of `parent`, with the space before it.
    fn take_out(&mut self, parent: &Element<'_>, child: &Element<'_>) {
        let gap = self.gap(parent, child);
        self.edit(gap.start..child.outer().end, "");
    }

    /// What one level of the file's elements is indented by more than the one
    /// it is in.
    fn step(&self) -> String {
        let root = &self.document.root;
        let first = root.children().next();
        let space = first
            .map(|first| self.space(root, first))
            .unwrap_or_default();
        match space.rsplit_once('\n') {
            Some((_, indent)) if !indent.is_empty() => indent.to_owned(),
            _ => "  ".to_owned(),
        }
    }

    /// The single text of a message, which is all an XLIFF unit holds.
    fn single(message: &Message) -> Result<&str, String> {
        match message.variants.as_slice() {
            [variant] if variant.when.is_empty() => Ok(&variant.text),
            _ => Err("an XLIFF unit holds one text, without variants".to_owned()),
        }
    }

    /// Makes `element` say `text`.
    fn content(&mut self, element: &Element<'_>, text: &str) -> Result<(), String> {
        if element.is_self_closing() {
            let open = self.text.get(element.start_tag()).unwrap_or_default();
            let open = open.trim_end_matches("/>").trim_end();
            let name = element.name();
            let escaped = self.escape(text)?;
            self.edit(element.outer(), format!("{open}>{escaped}</{name}>"));
            return Ok(());
        }
        let pieces = Pieces {
            pieces: self.document.within(element, 0),
            empty: element.inner().start,
        };
        match pieces.replace(text) {
            Ok(Some(replace)) => self.put(&sections([element]), replace),
            _ => Ok(()),
        }
    }

    /// Makes the sources, or the targets, of a unit's segments say `text`,
    /// changing no more than it must. A change in several segments is refused.
    fn fill(&mut self, elements: &[Option<&Element<'_>>], text: &str) -> Result<(), String> {
        let pieces = self.document.pieces(elements.iter().copied());
        if pieces.pieces.is_empty() {
            let first = elements.iter().flatten().next();
            let first = first.ok_or_else(|| "the unit has no source".to_owned())?;
            return self.content(first, text);
        }
        let replace = pieces
            .replace(text)
            .map_err(|()| "the change is in more than one segment".to_owned())?;
        match replace {
            Some(replace) => self.put(&sections(elements.iter().flatten().copied()), replace),
            None => Ok(()),
        }
    }

    /// Writes `replace` as what it is written in holds text.
    ///
    /// Within one CDATA section it is written as it is, where the section can
    /// hold it. Anywhere else, and where the section cannot, it is escaped as
    /// text, and a section it starts or ends in is closed before it and opened
    /// again after it. That one way also takes a `]]>`, which would end the
    /// section, and a `\r`, which a section reads as a line's end. A character
    /// XML cannot hold is refused either way.
    fn put(&mut self, sections: &[Section], replace: Replace) -> Result<(), String> {
        let Replace { mut at, text } = replace;
        let within = |byte: usize| {
            sections
                .iter()
                .find(|section| section.inner.start <= byte && byte <= section.inner.end)
        };
        let (first, last) = (within(at.start), within(at.end));
        if let (Some(first), Some(last)) = (first, last)
            && first == last
            && let Some(raw) = escape::cdata(&text, self.line)
        {
            let before = self.text.get(first.inner.start..at.start);
            let after = self.text.get(at.end..first.inner.end);
            let held = [before.unwrap_or_default(), &raw, after.unwrap_or_default()].concat();
            if !held.contains("]]>") {
                self.edit(at, raw);
                return Ok(());
            }
        }
        // Where the change reaches the edge of its section, the section's own
        // `<![CDATA[` or `]]>` goes, and no empty section is left.
        let (mut close, mut open) = ("", "");
        match first {
            Some(section) if at.start == section.inner.start => at.start = section.outer.start,
            Some(_) => close = "]]>",
            None => {}
        }
        match last {
            Some(section) if at.end == section.inner.end => at.end = section.outer.end,
            Some(_) => open = "<![CDATA[",
            None => {}
        }
        // Text it is written beside could make `]]>` with it, which text may
        // not hold. The `]` before it and the `>` after it are then written
        // again with it, so that the `>` is escaped. A side where a section is
        // closed or opened is markup, and makes nothing with it.
        let before = self.text.get(..at.start).unwrap_or_default();
        let brackets = if close.is_empty() {
            (before.len() - before.trim_end_matches(']').len()).min(2)
        } else {
            0
        };
        let after = self.text.get(at.end..).unwrap_or_default();
        let greater = ["]>", ">"]
            .into_iter()
            .find(|start| open.is_empty() && after.starts_with(start))
            .unwrap_or_default();
        let joined = ["]]".get(..brackets).unwrap_or_default(), &text, greater].concat();
        let text = if joined.contains("]]>") {
            at = at.start - brackets..at.end + greater.len();
            joined
        } else {
            text
        };
        let escaped = self.escape(&text)?;
        self.edit(at, format!("{close}{escaped}{open}"));
        Ok(())
    }

    fn sources<'u>(unit: &Unit<'u>) -> Vec<Option<&'u Element<'u>>> {
        unit.segments.iter().map(|segment| segment.source).collect()
    }

    fn targets<'u>(unit: &Unit<'u>) -> Vec<Option<&'u Element<'u>>> {
        unit.segments.iter().map(|segment| segment.target).collect()
    }

    fn said(&self, elements: &[Option<&Element<'_>>]) -> bool {
        !self
            .document
            .pieces(elements.iter().copied())
            .pieces
            .is_empty()
    }

    /// Takes the source text out: the unit, unless it keeps a translation.
    fn remove_source(&mut self, unit: &Unit<'_>, alone: bool) {
        if alone || !self.said(&Self::targets(unit)) {
            self.take_out(unit.parent, unit.element);
            return;
        }
        for source in unit.segments.iter().filter_map(|segment| segment.source) {
            if !source.inner().is_empty() {
                self.edit(source.inner(), "");
            }
        }
    }

    /// Takes the translation out: its targets, and the unit when it has no
    /// source text either.
    fn remove_target(&mut self, unit: &Unit<'_>) {
        if !self.said(&Self::sources(unit)) {
            self.take_out(unit.parent, unit.element);
            return;
        }
        for segment in &unit.segments {
            if let Some(target) = segment.target {
                self.take_out(segment.element, target);
            }
        }
    }

    fn put_source(&mut self, unit: &Unit<'_>, entry: &Entry) -> Result<(), String> {
        let text = Self::single(&entry.message)?;
        self.fill(&Self::sources(unit), text)?;
        self.describe(unit, entry.description.as_deref())
    }

    fn put_target(
        &mut self,
        unit: &Unit<'_>,
        entry: &Entry,
        states: &StateMap,
    ) -> Result<(), String> {
        let text = Self::single(&entry.message)?;
        let document = self.document;
        let now = document.state(unit);
        let state = entry
            .state
            .as_ref()
            .and_then(|state| states.write(state, now, |native| document.knows(native)));
        let targets = Self::targets(unit);
        if targets.iter().any(Option::is_some) {
            self.fill(&targets, text)?;
            let first = unit.segments.first();
            let holder = match document.version {
                Version::One => first.and_then(|segment| segment.target),
                Version::Two => first.map(|segment| segment.element),
            };
            if let (Some(state), Some(holder)) = (state, holder) {
                self.attribute(holder, "state", state)?;
            }
        } else {
            let [segment] = unit.segments.as_slice() else {
                return Err("a unit of several segments has no target to write in".to_owned());
            };
            let source = segment
                .source
                .ok_or_else(|| "the unit has no source".to_owned())?;
            let space = self.space(segment.element, source);
            let mut open = "<target".to_owned();
            if let Some(state) = state {
                match document.version {
                    Version::One => {
                        let state = escape::value(state, Quote::Double)?;
                        open = format!("{open} state=\"{state}\"");
                    }
                    Version::Two => self.attribute(segment.element, "state", state)?,
                }
            }
            let escaped = self.escape(text)?;
            let end = source.outer().end;
            self.edit(end..end, format!("{space}{open}>{escaped}</target>"));
        }
        self.describe(unit, entry.description.as_deref())
    }

    /// Sets the attribute `name` of `element` to `value`.
    fn attribute(&mut self, element: &Element<'_>, name: &str, value: &str) -> Result<(), String> {
        if let Some(attribute) = element.attribute(name) {
            let value = escape::value(value, attribute.quote())?;
            self.edit(attribute.value_span(), value);
            return Ok(());
        }
        let value = escape::value(value, Quote::Double)?;
        let after = element
            .attributes()
            .last()
            .map_or(element.name_span().end, |last| last.outer().end);
        self.edit(after..after, format!(" {name}=\"{value}\""));
        Ok(())
    }

    /// Makes the notes of `unit` say `description`, one note for it all.
    fn describe(&mut self, unit: &Unit<'_>, description: Option<&str>) -> Result<(), String> {
        let document = self.document;
        if document.description(unit).as_deref() == description {
            return Ok(());
        }
        let notes = unit.notes();
        let Some(description) = description else {
            match (document.version, unit.notes) {
                (Version::Two, Some(holder)) => self.take_out(unit.element, holder),
                _ => {
                    for note in notes {
                        self.take_out(unit.element, note);
                    }
                }
            }
            return Ok(());
        };
        if let (Some(first), Some(holder)) = (notes.first(), unit.notes) {
            self.content(first, description)?;
            for other in notes.iter().skip(1) {
                self.take_out(holder, other);
            }
            return Ok(());
        }
        let note = format!("<note>{}</note>", self.escape(description)?);
        let first = unit.segments.first();
        match (document.version, unit.notes) {
            (Version::One, _) => {
                // After the source and the target, whichever is last.
                let last = first
                    .into_iter()
                    .flat_map(|segment| [segment.source, segment.target])
                    .flatten()
                    .max_by_key(|element| element.outer().start);
                if let Some(last) = last {
                    let space = self.space(unit.element, last);
                    let end = last.outer().end;
                    self.edit(end..end, format!("{space}{note}"));
                }
            }
            (Version::Two, Some(holder)) => {
                let space = self.space(unit.element, holder);
                let inner = if space.contains('\n') {
                    space.clone() + &self.step()
                } else {
                    String::new()
                };
                let close = if space.contains('\n') {
                    space
                } else {
                    String::new()
                };
                let open = self.text.get(holder.start_tag()).unwrap_or_default();
                let open = open.trim_end_matches('>').trim_end_matches('/').trim_end();
                self.edit(
                    holder.outer(),
                    format!("{open}>{inner}{note}{close}</notes>"),
                );
            }
            (Version::Two, None) => {
                let Some(segment) = first else { return Ok(()) };
                let space = self.space(unit.element, segment.element);
                let inner = if space.contains('\n') {
                    space.clone() + &self.step()
                } else {
                    String::new()
                };
                let at = segment.element.outer().start;
                self.edit(
                    at..at,
                    format!("<notes>{inner}{note}{space}</notes>{space}"),
                );
            }
        }
        Ok(())
    }

    /// Adds a unit for `entry`: beside what it is beside in the source, by its
    /// `order`, or else after the others, or in the order of their keys where
    /// they are in that order.
    fn insert(
        &mut self,
        units: &[Unit<'_>],
        entry: &Entry,
        order: Order<'_>,
    ) -> Result<(), String> {
        let text = Self::single(&entry.message)?;
        let sorted = units.len() > 1 && units.is_sorted_by_key(|unit| unit.key.as_str());
        let key = entry.key.as_str();
        let next = units.binary_search_by_key(&key, |unit| unit.key.as_str());
        let next = units
            .get(next.unwrap_or_else(|next| next))
            .filter(|_| sorted);
        let beside = order.beside(&entry.key, |other| {
            units.iter().find(|unit| unit.key == other.as_str())
        });
        let (next, last) = match beside {
            Some(Beside::After(unit)) => (None, Some(unit)),
            Some(Beside::Before(unit)) => (Some(unit), None),
            None => (next, units.last()),
        };
        if let Some(next) = next {
            let space = self.space(next.parent, next.element);
            let unit = self.unit(units, key, text, entry.description.as_deref(), &space)?;
            let at = next.element.outer().start;
            self.edit(at..at, format!("{unit}{space}"));
        } else if let Some(last) = last {
            let space = self.space(last.parent, last.element);
            let unit = self.unit(units, key, text, entry.description.as_deref(), &space)?;
            let at = last.element.outer().end;
            self.edit(at..at, format!("{space}{unit}"));
        } else {
            let container = self
                .container()
                .ok_or_else(|| "the file has nowhere to put a unit".to_owned())?;
            if container.is_self_closing() {
                return Err("the file has nowhere to put a unit".to_owned());
            }
            let inside = self.text.get(container.inner()).unwrap_or_default();
            let space = if inside.contains('\n') && inside.trim().is_empty() {
                inside.to_owned() + &self.step()
            } else {
                String::new()
            };
            let unit = self.unit(units, key, text, entry.description.as_deref(), &space)?;
            let at = container.inner().start;
            self.edit(at..at, format!("{space}{unit}"));
        }
        Ok(())
    }

    /// Where the first unit of a file without units goes.
    fn container(&self) -> Option<&Element<'_>> {
        let file = self.document.root.child("file")?;
        match self.document.version {
            Version::One => file.child("body"),
            Version::Two => Some(file),
        }
    }

    /// A new unit, indented as one after `space`.
    fn unit(
        &self,
        units: &[Unit<'_>],
        key: &str,
        text: &str,
        description: Option<&str>,
        space: &str,
    ) -> Result<String, String> {
        let step = self.step();
        let (inner, end) = if space.contains('\n') {
            (format!("{space}{step}"), space.to_owned())
        } else {
            (String::new(), String::new())
        };
        let deeper = if inner.is_empty() {
            String::new()
        } else {
            format!("{inner}{step}")
        };
        let source = format!("<source>{}</source>", self.escape(text)?);
        let note = description
            .map(|description| self.escape(description))
            .transpose()?
            .map(|description| format!("<note>{description}</note>"));
        let attribute = escape::value(key, Quote::Double)?;
        let named = |name: &str| {
            units
                .iter()
                .any(|unit| unit.element.attribute(name).is_some())
        };
        Ok(match self.document.version {
            Version::One => {
                let resname = if named("resname") {
                    format!(" resname=\"{attribute}\"")
                } else {
                    String::new()
                };
                let note = note
                    .map(|note| format!("{inner}{note}"))
                    .unwrap_or_default();
                format!(
                    "<trans-unit id=\"{attribute}\"{resname}>{inner}{source}{note}{end}</trans-unit>"
                )
            }
            Version::Two => {
                let token = !key.is_empty()
                    && key
                        .chars()
                        .all(|char| char.is_alphanumeric() || "._-:".contains(char));
                let id = if token && !named("name") {
                    format!("id=\"{attribute}\"")
                } else {
                    let ids: Vec<&str> = units
                        .iter()
                        .filter_map(|unit| unit.element.value("id"))
                        .collect();
                    // One of as many numbers as there are units, and one more,
                    // is free.
                    let fresh = (1..=units.len() + 1)
                        .map(|number| format!("u{number}"))
                        .find(|id| !ids.contains(&id.as_str()))
                        .unwrap_or_default();
                    format!("id=\"{fresh}\" name=\"{attribute}\"")
                };
                let notes = note
                    .map(|note| format!("{inner}<notes>{deeper}{note}{inner}</notes>"))
                    .unwrap_or_default();
                format!(
                    "<unit {id}>{notes}{inner}<segment>{deeper}{source}{inner}</segment>{end}</unit>"
                )
            }
        })
    }
}

/// A CDATA section: where it is, and where what it holds is.
#[derive(Debug, PartialEq, Eq)]
struct Section {
    inner: Range<usize>,
    outer: Range<usize>,
}

/// The CDATA sections within `elements`, the ones in their elements included.
fn sections<'e>(elements: impl IntoIterator<Item = &'e Element<'e>>) -> Vec<Section> {
    elements
        .into_iter()
        .flat_map(Walk::new)
        .filter_map(|part| match part {
            Part::Node(Node::CData(text)) => Some(Section {
                inner: text.inner(),
                outer: text.outer(),
            }),
            _ => None,
        })
        .collect()
}

/// How the writer escapes what it writes. Every escape goes through here, and
/// one that cannot be made is why the change is refused.
mod escape {
    use lunarlight_xml::{Escape, LineEnd, Quote, is_char};

    use crate::xml::unwritable;

    /// `text` as the text of an element, with `line` for a line's end, `>`
    /// escaped throughout where `greater` says so, and XLIFF's inline markup
    /// kept as it is written.
    pub(super) fn text(text: &str, line: LineEnd, greater: bool) -> Result<String, String> {
        Escape::new()
            .line(line)
            .greater(greater)
            .text_keeping(text, super::super::inline)
            .map_err(unwritable)
    }

    /// `text` as it is written inside a CDATA section, with `line` for a
    /// line's end, or none where a section cannot hold it: a `]]>` would end
    /// the section, a `\r` is read as a line's end, and a character XML
    /// refuses is refused there too.
    pub(super) fn cdata(text: &str, line: LineEnd) -> Option<String> {
        if text.contains("]]>") || !text.chars().all(|char| char != '\r' && is_char(char)) {
            return None;
        }
        Some(match line {
            LineEnd::Lf => text.to_owned(),
            LineEnd::CrLf => text.replace('\n', "\r\n"),
        })
    }

    /// `value` as an attribute's value between `quote`s.
    pub(super) fn value(value: &str, quote: Quote) -> Result<String, String> {
        let value = Escape::new().attribute(value, quote);
        Ok(value.map_err(unwritable)?.into_owned())
    }
}
