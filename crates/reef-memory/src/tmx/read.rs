//! A TMX document, read as its translation units.
//!
//! A TMX file comes from another tool, so it is read as a stranger's: no
//! entity a document type declares is resolved, only the five XML defines and
//! characters by their number, so nothing in it is expanded. A document type
//! itself is passed over, because most tools write one.
//!
//! A segment is the text inside its `<seg>`, with the inline elements taken
//! away and what they hold kept: `<ph>`, `<bpt>`, `<ept>`, `<it>` and `<ut>`
//! hold the native code, such as `:name` or `<b>`, and `<hi>` and `<sub>` hold
//! text. So `Hello <ph x="1">:name</ph>` is `Hello :name`.

use std::borrow::Cow;

use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::error::Mistake;

/// What a TMX file holds that is read.
#[derive(Debug, Default)]
pub(crate) struct Document {
    /// The tool that wrote it, from its header.
    pub(crate) tool: Option<String>,
    /// Its translation units, in order.
    pub(crate) units: Vec<Tu>,
}

/// One translation unit.
#[derive(Debug, Default)]
pub(crate) struct Tu {
    /// Where it starts, in bytes.
    pub(crate) at: usize,
    pub(crate) creationdate: Option<String>,
    pub(crate) changedate: Option<String>,
    /// Its properties, by their type.
    pub(crate) props: Vec<(String, String)>,
    pub(crate) notes: Vec<String>,
    /// Its segments.
    pub(crate) tuvs: Vec<Tuv>,
}

/// One segment of a translation unit.
#[derive(Debug, Default)]
pub(crate) struct Tuv {
    /// Its language, as written.
    pub(crate) lang: String,
    pub(crate) seg: String,
    /// When it was changed or made. `OmegaT` dates segments, not units.
    pub(crate) date: Option<String>,
}

/// The text of a file in UTF-8, or `None` when it is neither UTF-8 nor UTF-16.
/// A file in UTF-16 starts with a byte order mark or with `<`, as XML asks.
pub(crate) fn decoded(bytes: &[u8]) -> Option<Cow<'_, str>> {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => std::str::from_utf8(rest).ok().map(Cow::Borrowed),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [b'<', 0, ..] => utf16(bytes, u16::from_le_bytes),
        [0, b'<', ..] => utf16(bytes, u16::from_be_bytes),
        _ => std::str::from_utf8(bytes).ok().map(Cow::Borrowed),
    }
}

fn utf16(bytes: &[u8], word: fn([u8; 2]) -> u16) -> Option<Cow<'static, str>> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let words = pairs.iter().map(|pair| word(*pair));
    let text: Result<String, _> = char::decode_utf16(words).collect();
    text.ok().map(Cow::Owned)
}

/// The document `text` holds.
pub(crate) fn read(text: &str) -> Result<Document, Mistake> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut state = State {
        text,
        ..State::default()
    };
    loop {
        let before = offset(reader.buffer_position());
        let event = reader.read_event().map_err(|error| {
            let at = offset(reader.error_position());
            let what = format!("this is no XML: {error}");
            Mistake::at(text, at, what, "write the file as XML, as TMX is")
        })?;
        match event {
            Event::Start(start) => state.open(&start, before)?,
            Event::End(end) => state.close(end.local_name().as_ref()),
            Event::Text(written) => state.push(&written.xml10_content()),
            Event::CData(written) => state.push(&written.xml10_content()),
            Event::GeneralRef(reference) => {
                let character = resolved(&reference).ok_or_else(|| {
                    let what = format!("`&{};` is no character XML defines", &*reference);
                    let fix = "write the character itself, or `&#` and its number";
                    Mistake::at(text, before, what, fix)
                })?;
                state.push(character.encode_utf8(&mut [0; 4]));
            }
            Event::Eof => break,
            // A declaration, a document type, a comment or a processing
            // instruction says nothing about the translations.
            _ => {}
        }
    }
    if state.root {
        Ok(state.document)
    } else {
        let what = "this is no TMX: it has no <tmx>";
        Err(Mistake::at(
            text,
            0,
            what,
            "export a TMX file from the tool",
        ))
    }
}

/// Where the reading of a document is.
#[derive(Default)]
struct State<'t> {
    text: &'t str,
    document: Document,
    /// Whether a `<tmx>` was seen.
    root: bool,
    /// The unit being read.
    tu: Option<Tu>,
    /// The language and the date of the `<tuv>` being read.
    language: Option<String>,
    date: Option<String>,
    /// The text of the segment, property or note being read.
    buffer: Option<String>,
    /// The type of the property being read.
    kind: Option<String>,
}

impl State<'_> {
    /// An element opens at `before`.
    fn open(&mut self, start: &BytesStart<'_>, before: usize) -> Result<(), Mistake> {
        let attribute = |name| attribute(self.text, before, start, name);
        match start.local_name().as_ref() {
            "tmx" => self.root = true,
            "header" => self.document.tool = attribute("creationtool")?,
            "tu" => {
                self.tu = Some(Tu {
                    at: before,
                    creationdate: attribute("creationdate")?,
                    changedate: attribute("changedate")?,
                    ..Tu::default()
                });
            }
            "tuv" => {
                // TMX 1.1 named it `lang`.
                self.language = attribute("xml:lang")?.or(attribute("lang")?);
                self.date = attribute("changedate")?.or(attribute("creationdate")?);
            }
            "seg" | "note" => self.buffer = Some(String::new()),
            "prop" => {
                self.kind = attribute("type")?;
                self.buffer = Some(String::new());
            }
            _ => {}
        }
        Ok(())
    }

    /// The element `name` closes.
    fn close(&mut self, name: &str) {
        let read = match name {
            "seg" => self
                .buffer
                .take()
                .zip(self.language.clone())
                .map(|(seg, lang)| {
                    Read::Seg(Tuv {
                        lang,
                        seg,
                        date: self.date.clone(),
                    })
                }),
            "note" => self.buffer.take().map(Read::Note),
            "prop" => self
                .buffer
                .take()
                .zip(self.kind.take())
                .map(|(value, kind)| Read::Prop(kind, value)),
            "tuv" => {
                self.language = None;
                None
            }
            "tu" => {
                self.document.units.extend(self.tu.take());
                None
            }
            _ => None,
        };
        if let (Some(read), Some(tu)) = (read, self.tu.as_mut()) {
            match read {
                Read::Seg(tuv) => tu.tuvs.push(tuv),
                Read::Note(note) => tu.notes.push(note),
                Read::Prop(kind, value) => tu.props.push((kind, value)),
            }
        }
    }

    /// Adds `text` to the segment, property or note being read, if any.
    fn push(&mut self, text: &str) {
        if let Some(buffer) = &mut self.buffer {
            buffer.push_str(text);
        }
    }
}

/// What an element that ended held.
enum Read {
    Seg(Tuv),
    Note(String),
    Prop(String, String),
}

fn offset(position: u64) -> usize {
    usize::try_from(position).unwrap_or(usize::MAX)
}

/// The character a reference stands for, when it is one XML defines.
fn resolved(reference: &BytesRef<'_>) -> Option<char> {
    match &**reference {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "apos" => Some('\''),
        "quot" => Some('"'),
        _ => reference.resolve_char_ref().ok().flatten(),
    }
}

/// The value of the attribute `name` of the element `start`, at `before`.
fn attribute(
    text: &str,
    before: usize,
    start: &BytesStart<'_>,
    name: &str,
) -> Result<Option<String>, Mistake> {
    let wrong = |error: &dyn std::fmt::Display| {
        let what = format!("the attribute `{name}` cannot be read: {error}");
        Mistake::at(
            text,
            before,
            what,
            "write it as name=\"value\", with `&amp;` for a `&`",
        )
    };
    let Some(found) = start
        .try_get_attribute(name)
        .map_err(|error| wrong(&error))?
    else {
        return Ok(None);
    };
    let value = found
        .normalized_value(XmlVersion::Implicit1_0)
        .map_err(|error| wrong(&error))?;
    Ok(Some(value.into_owned()))
}
