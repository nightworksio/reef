//! An MJML template: its title, its preheader, and a message for each block
//! of text and each image's description.

use std::ops::Range;

use lunarlight_xml::{Element, Escape, LineEnd, Node, Options};

use super::Template;
use crate::document::{self, Document};
use crate::segment::{self, Form, Part, Prefix, Segment};
use crate::{Error, File, xml};

/// How deep elements are read.
const DEPTH: usize = 128;

/// The elements whose text is a message.
const TEXTS: [&str; 6] = [
    "mj-text",
    "mj-button",
    "mj-navbar-link",
    "mj-accordion-title",
    "mj-accordion-text",
    "mj-social-element",
];

/// The elements within a text that hold a block of it each.
const BLOCKS: [&str; 18] = [
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "td",
    "th",
    "div",
    "blockquote",
    "ul",
    "ol",
    "table",
    "tbody",
    "thead",
    "tr",
];

/// The elements within a text that are kept whole.
const WHOLE: [&str; 3] = ["code", "pre", "style"];

/// The elements whose content is never read.
const SKIPPED: [&str; 5] = [
    "mj-raw",
    "mj-style",
    "mj-attributes",
    "mj-font",
    "mj-html-attributes",
];

/// An MJML template.
pub(crate) struct Mjml;

impl Document for Mjml {
    fn segments(&self, _: &File<'_>, text: &str) -> Result<Vec<Segment>, Error> {
        let document = lunarlight_xml::parse(text, Options::new(DEPTH)).map_err(|error| {
            Error::at(
                text,
                error.at(),
                format!("this is not MJML: {}", error.reason()),
            )
        })?;
        let mut reader = Reader {
            text,
            segments: Vec::new(),
            number: 0,
        };
        reader.element(document.root());
        Ok(reader.segments)
    }

    fn escape(&self, file: &File<'_>) -> Box<document::Escape> {
        let line = if file.text.contains("\r\n") {
            LineEnd::CrLf
        } else {
            LineEnd::Lf
        };
        let escape = Escape::new().line(line).greater(file.text.contains("&gt;"));
        Box::new(move |text| Ok(escape.text(text).map_err(xml::unwritable)?.into_owned()))
    }
}

struct Reader<'t> {
    text: &'t str,
    segments: Vec<Segment>,
    /// The messages of the body so far.
    number: usize,
}

impl Reader<'_> {
    fn element(&mut self, element: &Element<'_>) {
        let name = element.local();
        match name {
            "mj-title" => self.head(element, "title"),
            "mj-preview" => self.head(element, "preheader"),
            "mj-image" => {
                if let Some(alt) = element.attribute("alt") {
                    self.number += 1;
                    self.segments.push(Segment {
                        key: self.number.to_string(),
                        range: alt.value_span(),
                        message: alt.value().to_owned(),
                        form: Form::Attribute(alt.quote()),
                    });
                }
            }
            _ if TEXTS.contains(&name) => self.blocks(element),
            _ if SKIPPED.contains(&name) => {}
            _ => element.children().for_each(|child| self.element(child)),
        }
    }

    /// The text of `element` in the template's head, which has one of it: of
    /// several MJML takes the last, also where that says nothing.
    fn head(&mut self, element: &Element<'_>, key: &str) {
        self.segments.retain(|segment| segment.key != key);
        self.text(element, key.to_owned());
    }

    /// The text of `element`, or of each block in it.
    fn blocks(&mut self, element: &Element<'_>) {
        if element
            .children()
            .any(|child| BLOCKS.contains(&child.local()))
        {
            for child in element.children() {
                if BLOCKS.contains(&child.local()) {
                    self.blocks(child);
                }
            }
        } else {
            self.number += 1;
            self.text(element, self.number.to_string());
        }
    }

    /// What `element` holds, as one segment, without the space around it.
    fn text(&mut self, element: &Element<'_>, key: String) {
        let inner = element.inner();
        let written = self.text.get(inner.clone()).unwrap_or_default();
        let start = inner.start + (written.len() - written.trim_start().len());
        let end = inner.start + written.trim_end().len();
        if start >= end {
            return;
        }
        let mut inline = Inline {
            text: self.text,
            template: Template::new(self.text.get(start..end).unwrap_or_default()),
            range: start..end,
            parts: Vec::new(),
            words: String::new(),
            before: None,
        };
        inline.nodes(element.content());
        inline.flush();
        let segment = Segment::prose(key, start..end, &inline.parts, Prefix::Space, "".into());
        self.segments.push(segment);
    }
}

/// The parts of a text, as they are read.
struct Inline<'t> {
    text: &'t str,
    /// Where the text is, without the space around it.
    range: Range<usize>,
    /// What a template engine fills in, in that text.
    template: Template<'t>,
    parts: Vec<Part>,
    /// The words read since the last part.
    words: String,
    /// The character before, for Blade's directives.
    before: Option<char>,
}

impl Inline<'_> {
    fn nodes(&mut self, nodes: &[Node<'_>]) {
        for node in nodes {
            match node {
                Node::Text(text) => self.chars(text.chars()),
                Node::Element(element) if !WHOLE.contains(&element.local()) => {
                    match element.end_tag() {
                        Some(end) => {
                            self.kept(element.start_tag());
                            self.nodes(element.content());
                            self.kept(end);
                        }
                        None => self.kept(element.outer()),
                    }
                }
                _ => self.kept(node.outer()),
            }
        }
    }

    fn kept(&mut self, range: Range<usize>) {
        self.flush();
        let range = range.start.max(self.range.start)..range.end.min(self.range.end);
        if let Some(raw) = self.text.get(range).filter(|raw| !raw.is_empty()) {
            self.parts.push(Part::Kept(raw.to_owned()));
        }
        self.before = None;
    }

    /// The words read so far, as a part.
    fn flush(&mut self) {
        segment::text(&mut self.parts, &self.words);
        self.words.clear();
    }

    fn chars(&mut self, chars: lunarlight_xml::Chars<'_>) {
        let within = self.range.clone();
        let mut chars = chars
            .filter(|(at, _)| at.start >= within.start && at.end <= within.end)
            .peekable();
        while let Some((range, char)) = chars.next() {
            let found = self
                .template
                .at(range.start - self.range.start, self.before);
            if let Some(length) = found {
                let end = range.start + length;
                self.kept(range.start..end);
                while chars.next_if(|(range, _)| range.start < end).is_some() {}
                continue;
            }
            self.before = Some(char);
            if !char.is_whitespace() {
                self.words.push(char);
                continue;
            }
            let mut run = String::from(char);
            while let Some((_, char)) = chars.next_if(|(_, char)| char.is_whitespace()) {
                run.push(char);
            }
            if run.contains('\n') {
                self.flush();
                self.parts.push(Part::Soft);
            } else {
                self.words.push_str(&run);
            }
        }
    }
}
