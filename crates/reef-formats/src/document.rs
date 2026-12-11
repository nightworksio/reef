//! A document as a catalog: its messages are its segments, by their place.
//!
//! A segment's key says where it is, so a document's messages are changed
//! in place and never added or taken out one by one: a translation starts as
//! a copy of its source, and takes the source's shape again when that
//! changes. What is written is read again, and a text that would not read
//! back as itself, or would change the shape of the document, is refused.

use std::collections::BTreeMap;

use reef_model::{Catalog, Entry, Key, Message};

use crate::edits::Edits;
use crate::segment::{self, Form, Lines, Page, Segment};
use crate::{Change, Error, File, front, xml};

/// A kind of document.
pub(crate) trait Document {
    /// Every segment of `text`, in order: those without words too, so that a
    /// write sees the whole shape of the document.
    ///
    /// # Errors
    ///
    /// When the text is not this kind of document.
    fn segments(&self, file: &File<'_>, text: &str) -> Result<Vec<Segment>, Error>;

    /// How `file` writes text, or why it cannot hold it.
    fn escape(&self, _: &File<'_>) -> Box<Escape> {
        Box::new(|text| Ok(text.to_owned()))
    }

    /// Whether a word may start a line, where the document gives a line's
    /// start a meaning. An empty one, which is none, starts no line.
    fn starts(&self, word: &str) -> bool {
        !word.is_empty()
    }
}

/// Writes text as a document does, or says why it cannot.
pub(crate) type Escape = dyn Fn(&str) -> Result<String, String>;

/// Whether the name of `file` ends in `.extension`, in any case.
pub(crate) fn extension(file: &File<'_>, extension: &str) -> bool {
    file.place
        .path
        .rsplit_once('.')
        .is_some_and(|(_, after)| after.eq_ignore_ascii_case(extension))
}

/// The document's one catalog.
pub(crate) fn read(document: &dyn Document, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
    let segments = document.segments(file, file.text)?;
    let entries = segments
        .into_iter()
        .filter(Segment::has_words)
        .map(|segment| Entry {
            key: Key::new(segment.key),
            message: Message::new(file.files.syntax, segment.message),
            description: None,
            state: None,
            references: Vec::new(),
        });
    Ok(vec![Catalog {
        path: file.place.path.clone(),
        locale: file.place.locale.clone(),
        namespace: None,
        entries: entries.collect(),
    }])
}

/// The document with `changes` made.
pub(crate) fn write(
    document: &dyn Document,
    file: &File<'_>,
    changes: &[Change],
) -> Result<String, Error> {
    let segments = document.segments(file, file.text)?;
    // Of two with one key, the first is the one a change is for.
    let places = segments.iter().enumerate().rev();
    let places: BTreeMap<&str, usize> = places
        .map(|(at, segment)| (segment.key.as_str(), at))
        .collect();
    let mut wanted: BTreeMap<usize, String> = BTreeMap::new();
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
        let at = places.get(key.as_str()).copied();
        match change {
            Change::Put { entry, .. } => {
                let at = at.ok_or_else(|| {
                    refused("a document's messages are its blocks, and it has none of this name")
                })?;
                let [variant] = entry.message.variants.as_slice() else {
                    return Err(refused("a block of a document has one text"));
                };
                wanted.insert(at, variant.text.clone());
            }
            Change::Remove { .. } => {
                if at
                    .and_then(|at| segments.get(at))
                    .is_some_and(Segment::has_words)
                {
                    return Err(refused(
                        "a block of a document is not taken out alone: the document takes its source's shape",
                    ));
                }
            }
        }
    }
    wanted.retain(|at, text| {
        segments
            .get(*at)
            .is_some_and(|segment| segment.message != *text)
    });
    let escape = document.escape(file);
    let mut page = Page::new(file.text);
    let mut options = Vec::new();
    for (at, segment, text) in wanted
        .iter()
        .filter_map(|(at, text)| Some((*at, segments.get(*at)?, text)))
    {
        let texts =
            texts(document, &*escape, &mut page, segment, text).map_err(|why| Error::Refused {
                key: Key::new(segment.key.clone()),
                why,
            })?;
        options.push((at, text.clone(), texts));
    }
    // All at once, as the file has them, and one by one where that is not
    // read back as it was meant.
    let mut edits = Edits::default();
    for (at, _, texts) in &options {
        if let (Some(segment), Some(text)) = (segments.get(*at), texts.first()) {
            edits.replace(segment.range.clone(), text.clone());
        }
    }
    let written = edits.apply(file.text);
    if holds(document, file, &segments, &written, &wanted) {
        return Ok(written);
    }
    let mut written = file.text.to_owned();
    let mut done: BTreeMap<usize, String> = BTreeMap::new();
    for (at, message, texts) in options {
        // Each write before this one held, so the segments are where they
        // were.
        let now = document.segments(file, &written)?;
        let (range, key) = now
            .get(at)
            .map(|segment| (segment.range.clone(), segment.key.clone()))
            .unwrap_or_default();
        done.insert(at, message);
        let found = texts.into_iter().find_map(|text| {
            let mut edits = Edits::default();
            edits.replace(range.clone(), text);
            let candidate = edits.apply(&written);
            holds(document, file, &segments, &candidate, &done).then_some(candidate)
        });
        written = found.ok_or_else(|| Error::Refused {
            key: Key::new(key),
            why: "the text would not be read back as itself: it changes the document around it"
                .to_owned(),
        })?;
    }
    Ok(written)
}

/// The texts a segment's `message` may be written as, the first first.
fn texts(
    document: &dyn Document,
    escape: &Escape,
    page: &mut Page<'_>,
    segment: &Segment,
    message: &str,
) -> Result<Vec<String>, String> {
    match &segment.form {
        Form::Prose { kept, shape } => {
            let lines = Lines::of(page, &segment.range, shape);
            let starts = |word: &str| document.starts(word);
            segment::written(message, kept, &lines, escape, &starts)
        }
        Form::Value(quoting) => Ok(front::written(message, quoting)),
        Form::Attribute(quote) => {
            let value = lunarlight_xml::Escape::new().attribute(message, *quote);
            Ok(vec![value.map_err(xml::unwritable)?.into_owned()])
        }
    }
}

/// Whether `written` has the segments of `before`, in their places, with the
/// messages of `wanted` and every other as it was.
fn holds(
    document: &dyn Document,
    file: &File<'_>,
    before: &[Segment],
    written: &str,
    wanted: &BTreeMap<usize, String>,
) -> bool {
    let Ok(after) = document.segments(file, written) else {
        return false;
    };
    after.len() == before.len()
        && before
            .iter()
            .zip(&after)
            .enumerate()
            .all(|(at, (before, after))| {
                let message = wanted.get(&at).unwrap_or(&before.message);
                before.key == after.key && after.message == *message
            })
}
