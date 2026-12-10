//! A TMX document, read as its translation units.
//!
//! A TMX file comes from another tool, so it is read as a stranger's, by
//! `lunarlight-xml`: no entity a document type declares is resolved, only the
//! five XML defines and characters by their number, so nothing in it is
//! expanded. A document type that only names its definition is passed over,
//! because most tools write one, and one that declares anything is refused.
//! The file is read a `<tu>` at a time, so a large memory is never held whole
//! as a tree.
//!
//! A segment is the text inside its `<seg>`, with the inline elements taken
//! away and what they hold kept: `<ph>`, `<bpt>`, `<ept>`, `<it>` and `<ut>`
//! hold the native code, such as `:name` or `<b>`, and `<hi>` and `<sub>` hold
//! text. So `Hello <ph x="1">:name</ph>` is `Hello :name`.

use std::borrow::Cow;

use lunarlight_xml::{Doctype, Element, Error, Event, Kind, Options, Reader};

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

/// How deep elements nest in a TMX file at most. A segment is five deep, and
/// its inline elements a few more.
const DEPTH: usize = 128;

/// The document `text` holds.
pub(crate) fn read(text: &str) -> Result<Document, Mistake> {
    let options = Options::new(DEPTH).doctype(Doctype::Named);
    let mut reader = Reader::new(text, options);
    let mut document = Document::default();
    let mut rooted = false;
    loop {
        let element = match reader.read().map_err(|error| refused(text, error))? {
            Event::Start(element) => element,
            Event::Eof => break,
            // A declaration, a document type, a comment, an instruction or
            // text between the units says nothing about the translations.
            _ => continue,
        };
        if !rooted && element.local() != "tmx" {
            let what = "this is no TMX: it has no <tmx>";
            return Err(Mistake::at(
                text,
                0,
                what,
                "export a TMX file from the tool",
            ));
        }
        rooted = true;
        match element.local() {
            "header" => document.tool = owned(element.value("creationtool")),
            "tu" => {
                let tu = reader
                    .complete(element)
                    .map_err(|error| refused(text, error))?;
                document.units.push(unit(&tu));
            }
            _ => {}
        }
    }
    Ok(document)
}

/// The mistake `error` is in `text`.
fn refused(text: &str, error: Error) -> Mistake {
    let at = error.at();
    match error.reason() {
        Kind::Entity => {
            // It is at the `&` of a reference, which ends at its `;`.
            let rest = text.get(at..).unwrap_or_default();
            let reference = rest.get(..rest.find(';').map_or(0, |end| end + 1));
            let what = format!(
                "`{}` is no character XML defines",
                reference.unwrap_or_default()
            );
            let fix = "write the character itself, or `&#` and its number";
            Mistake::at(text, at, what, fix)
        }
        Kind::Doctype => Mistake::at(
            text,
            at,
            "this TMX declares what its document type holds, which is not read",
            "remove the declarations between `[` and `]`, or the document type",
        ),
        kind => Mistake::at(
            text,
            at,
            format!("this is no XML: {kind}"),
            "write the file as XML, as TMX is",
        ),
    }
}

/// The unit `tu` is. A property or a note of one of its segments is the
/// unit's.
fn unit(tu: &Element<'_>) -> Tu {
    let mut unit = Tu {
        at: tu.start_tag().start,
        creationdate: owned(tu.value("creationdate")),
        changedate: owned(tu.value("changedate")),
        ..Tu::default()
    };
    for child in tu.children() {
        if child.local() != "tuv" {
            remark(&mut unit, child);
            continue;
        }
        child.children().for_each(|inner| remark(&mut unit, inner));
        // TMX 1.1 named it `lang`.
        let Some(lang) = child.value("xml:lang").or_else(|| child.value("lang")) else {
            continue;
        };
        let date = child
            .value("changedate")
            .or_else(|| child.value("creationdate"));
        unit.tuvs.extend(child.children_named("seg").map(|seg| Tuv {
            lang: lang.to_owned(),
            seg: seg.text(),
            date: owned(date),
        }));
    }
    unit
}

/// Adds `element` to `unit` when it is a property with a type, or a note.
fn remark(unit: &mut Tu, element: &Element<'_>) {
    match element.local() {
        "prop" => unit
            .props
            .extend(owned(element.value("type")).map(|kind| (kind, element.text()))),
        "note" => unit.notes.push(element.text()),
        _ => {}
    }
}

fn owned(value: Option<&str>) -> Option<String> {
    value.map(str::to_owned)
}
