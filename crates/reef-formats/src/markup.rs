//! XML read into elements that know where in the text they are, for the
//! formats written in it.
//!
//! Only what such a file needs is read: elements, their attributes and their
//! text. An entity other than XML's own five is an error, and so is a DTD
//! inside the file, so reading a file never makes it larger than it is. A
//! `<!DOCTYPE>` that only names one, as every property list does, is passed
//! over and never fetched.

use std::ops::Range;

use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::Error;

/// The most elements within each other. Building and walking the tree go one
/// call deeper for each.
const DEEPEST: usize = 128;

/// One element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element<'t> {
    /// Its name, with its prefix: `xliff:g`.
    pub(crate) name: &'t str,
    /// Its attributes, by name, with their values read.
    pub(crate) attributes: Vec<(&'t str, String)>,
    /// From its `<` to the `>` that ends it.
    pub(crate) outer: Range<usize>,
    /// What is between its tags. An element written `<a/>` has none, at the
    /// end of its tag.
    pub(crate) inner: Range<usize>,
    /// What is in it, in order.
    pub(crate) content: Vec<Content<'t>>,
}

/// A part of what an element holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Content<'t> {
    /// An element.
    Element(Element<'t>),
    /// Text, with its references read and its line ends made `\n`.
    Text(String),
    /// What a `<![CDATA[…]]>` holds, as it is written.
    CData(&'t str),
    /// A comment or a processing instruction.
    Other,
}

impl<'t> Element<'t> {
    /// The value of an attribute.
    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        let found = self.attributes.iter().find(|(named, _)| *named == name);
        found.map(|(_, value)| value.as_str())
    }

    /// The elements within it, in order.
    pub(crate) fn children(&self) -> impl Iterator<Item = &Element<'t>> {
        self.content.iter().filter_map(|content| match content {
            Content::Element(element) => Some(element),
            _ => None,
        })
    }

    /// Its text, with that of the elements in it.
    pub(crate) fn text(&self) -> String {
        let mut text = String::new();
        for content in &self.content {
            match content {
                Content::Element(element) => text.push_str(&element.text()),
                Content::Text(part) => text.push_str(part),
                Content::CData(part) => text.push_str(&lines(part)),
                Content::Other => {}
            }
        }
        text
    }
}

/// The element that is the whole file.
///
/// # Errors
///
/// When the text is not XML, or asks for what is not read.
pub(crate) fn parse(text: &str) -> Result<Element<'_>, Error> {
    let mut reader = Reader::from_str(text);
    let mut open: Vec<Element<'_>> = Vec::new();
    let mut root = None;
    loop {
        let start = position(&reader);
        let event = reader
            .read_event()
            .map_err(|error| Error::at(text, position_of_error(&reader), error.to_string()))?;
        let end = position(&reader);
        let content = match event {
            Event::Start(tag) => {
                if open.len() >= DEEPEST {
                    return Err(Error::at(text, start, "the elements are too deep"));
                }
                open.push(element(text, &tag, start..end, end..end)?);
                continue;
            }
            Event::End(_) => {
                // quick-xml has matched the end with its start.
                let Some(mut element) = open.pop() else { break };
                element.inner.end = start;
                element.outer.end = end;
                Content::Element(element)
            }
            Event::Empty(tag) => Content::Element(element(text, &tag, start..end, end..end)?),
            Event::Text(_) => Content::Text(lines(text.get(start..end).unwrap_or_default())),
            Event::GeneralRef(reference) => Content::Text(entity(text, start, &reference)?),
            Event::CData(_) => {
                let written = text.get(start..end).unwrap_or_default();
                let inside = written.strip_prefix("<![CDATA[");
                Content::CData(
                    inside
                        .and_then(|cdata| cdata.strip_suffix("]]>"))
                        .unwrap_or(""),
                )
            }
            Event::DocType(doctype) => {
                if doctype.contains('[') {
                    return Err(Error::at(text, start, "a DTD inside the file is not read"));
                }
                Content::Other
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => Content::Other,
            Event::Eof => break,
        };
        match (open.last_mut(), content) {
            (Some(parent), content) => add(&mut parent.content, content),
            (None, Content::Element(element)) if root.is_none() => root = Some(element),
            (None, Content::Element(_)) => {
                return Err(Error::at(text, start, "a second root element"));
            }
            (None, Content::Text(text)) if text.trim().is_empty() => {}
            (None, Content::Text(_) | Content::CData(_)) => {
                let written = text.get(start..end).unwrap_or_default();
                let at = start + written.len() - written.trim_start().len();
                return Err(Error::at(text, at, "text outside the root element"));
            }
            (None, Content::Other) => {}
        }
    }
    if let Some(element) = open.last() {
        let what = format!("the file ends before `</{}>`", element.name);
        return Err(Error::at(text, text.len(), what));
    }
    root.ok_or_else(|| Error::at(text, text.len(), "an element was expected"))
}

fn position(reader: &Reader<&[u8]>) -> usize {
    usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX)
}

fn position_of_error(reader: &Reader<&[u8]>) -> usize {
    usize::try_from(reader.error_position()).unwrap_or(usize::MAX)
}

fn element<'t>(
    text: &'t str,
    tag: &BytesStart<'_>,
    outer: Range<usize>,
    inner: Range<usize>,
) -> Result<Element<'t>, Error> {
    // The tag is read again from the text, so its names borrow from that.
    let written = text.get(outer.clone()).unwrap_or_default();
    let name_length = tag.name().as_ref().len();
    let name = written.get(1..=name_length).unwrap_or_default();
    let mut attributes = Vec::new();
    for attribute in tag.attributes() {
        let invalid =
            |error: &dyn std::fmt::Display| Error::at(text, outer.start, error.to_string());
        let attribute = attribute.map_err(|error| invalid(&error))?;
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|error| invalid(&error))?;
        // The name is in the tag, which is in the text.
        let key = attribute.key.as_ref();
        let at = written.find(key).unwrap_or_default();
        let key = written.get(at..at + key.len()).unwrap_or_default();
        attributes.push((key, value.into_owned()));
    }
    Ok(Element {
        name,
        attributes,
        outer,
        inner,
        content: Vec::new(),
    })
}

/// What a reference stands for.
fn entity(text: &str, at: usize, reference: &BytesRef<'_>) -> Result<String, Error> {
    let unknown = || {
        let written = text.get(at..).and_then(|rest| rest.split(';').next());
        let what = format!(
            "`{};` is not one of XML's own entities",
            written.unwrap_or("&")
        );
        Error::at(text, at, what)
    };
    if reference.is_char_ref() {
        let character = reference.resolve_char_ref().ok().flatten();
        return character.map(String::from).ok_or_else(unknown);
    }
    let character = match reference.as_ref() {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "apos" => '\'',
        "quot" => '"',
        _ => return Err(unknown()),
    };
    Ok(character.into())
}

/// Adds to what an element holds, as one text where two texts meet.
fn add<'t>(content: &mut Vec<Content<'t>>, part: Content<'t>) {
    if let (Some(Content::Text(last)), Content::Text(more)) = (content.last_mut(), &part) {
        last.push_str(more);
    } else {
        content.push(part);
    }
}

/// Text with its line ends made `\n`, as XML reads them.
pub(crate) fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_element_knows_where_it_is() {
        let text = "<?xml version=\"1.0\"?>\n<!-- a -->\n<a b='1 &amp; 2'>x &lt; <c/><d>y</d><![CDATA[<z>]]></a>\n";
        let root = parse(text).expect("it is XML");
        assert_eq!(root.name, "a");
        assert_eq!(root.attribute("b"), Some("1 & 2"));
        assert_eq!(root.attribute("c"), None);
        assert_eq!(&text[root.outer.clone()], &text[33..text.len() - 1]);
        let inner = &text[root.inner.clone()];
        assert_eq!(inner, "x &lt; <c/><d>y</d><![CDATA[<z>]]>");
        let children: Vec<&str> = root.children().map(|child| child.name).collect();
        assert_eq!(children, ["c", "d"]);
        let c = root.children().next().expect("it has c");
        assert_eq!(&text[c.outer.clone()], "<c/>");
        assert_eq!(c.inner, c.outer.end..c.outer.end);
        assert_eq!(root.content[0], Content::Text("x < ".to_owned()));
        assert_eq!(root.content[3], Content::CData("<z>"));
        assert_eq!(root.text(), "x < y<z>");
    }

    #[test]
    fn line_ends_are_read_as_xml_reads_them() {
        let root = parse("<a>1\r\n2\r3<!-- x --><?p?></a>").expect("it is XML");
        assert_eq!(root.text(), "1\n2\n3");
        assert_eq!(root.content[1], Content::Other);
    }

    #[test]
    fn what_is_not_read_is_an_error_with_its_line() {
        let deep = "<a>".repeat(DEEPEST + 1);
        for (text, error) in [
            ("", "line 1: an element was expected"),
            ("<a>\n<b></a>", "line 2: "),
            (
                "<a>\n&nbsp;</a>",
                "line 2: `&nbsp;` is not one of XML's own entities",
            ),
            (
                "<a>&#xD800;</a>",
                "line 1: `&#xD800;` is not one of XML's own entities",
            ),
            (
                "<!DOCTYPE a [\n<!ENTITY b \"c\">]>\n<a>&b;</a>",
                "line 1: a DTD inside",
            ),
            ("<a/>\n<b/>", "line 2: a second root element"),
            ("<a/>\nb", "line 2: text outside the root element"),
            ("<a>\n<b>", "line 2: the file ends before `</b>`"),
            ("</a>", "line 1: "),
            ("<a b='1' b='2'/>", "line 1: "),
            ("<a b='&c;'/>", "line 1: "),
            (deep.as_str(), "line 1: the elements are too deep"),
        ] {
            let found = parse(text).expect_err(text).to_string();
            assert!(found.starts_with(error), "{text}: {found}");
        }
    }

    #[test]
    fn a_dtd_that_only_names_itself_is_passed_over() {
        let text = "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"x.dtd\">\n<plist/>";
        assert_eq!(parse(text).expect("it is XML").name, "plist");
    }
}
