//! XML, with where in the text each part of it is.
//!
//! It reads what a catalog needs and no more: elements, attributes, text,
//! CDATA, comments and processing instructions. A DTD is refused, and with it
//! every entity but XML's own five and character references, so a file cannot
//! make Reef expand one.

use std::ops::Range;

use crate::Error;
use crate::pieces::Piece;

/// The most elements open within each other. An element owns the ones in it,
/// so letting one go goes one call deeper for each, and a file nested without
/// end would overflow the stack.
const DEEPEST: usize = 128;

/// An element, and where each part of it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    /// Its name, with its prefix.
    pub(crate) name: Range<usize>,
    /// Its start tag, or the whole of it when it is empty: `<a/>`.
    pub(crate) start: Range<usize>,
    /// Its end tag, unless it is empty.
    pub(crate) end: Option<Range<usize>>,
    pub(crate) attributes: Vec<Attribute>,
    /// Its child elements. What is between them is found by place.
    pub(crate) children: Vec<Element>,
}

/// One attribute of a start tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attribute {
    pub(crate) name: Range<usize>,
    /// Within its quotes.
    pub(crate) value: Range<usize>,
    /// What it says.
    pub(crate) decoded: String,
}

impl Element {
    /// Its name without its prefix.
    pub(crate) fn local<'t>(&self, text: &'t str) -> &'t str {
        let name = text.get(self.name.clone()).unwrap_or_default();
        name.rsplit(':').next().unwrap_or(name)
    }

    /// The attribute called `name`.
    pub(crate) fn attribute(&self, text: &str, name: &str) -> Option<&Attribute> {
        self.attributes
            .iter()
            .find(|attribute| text.get(attribute.name.clone()) == Some(name))
    }

    /// What the attribute called `name` says.
    pub(crate) fn value(&self, text: &str, name: &str) -> Option<&str> {
        Some(self.attribute(text, name)?.decoded.as_str())
    }

    /// Its first child element called `local`, whatever its prefix.
    pub(crate) fn child(&self, text: &str, local: &str) -> Option<&Self> {
        self.children
            .iter()
            .find(|child| child.local(text) == local)
    }

    /// Everything between its tags. Where an empty element's would be: just
    /// before its `/>`.
    pub(crate) fn inner(&self) -> Range<usize> {
        match &self.end {
            Some(end) => self.start.end..end.start,
            None => self.start.end - 2..self.start.end - 2,
        }
    }

    /// From its start tag to its end tag.
    pub(crate) fn whole(&self) -> Range<usize> {
        self.start.start..self.end.as_ref().map_or(self.start.end, |end| end.end)
    }

    /// The pieces of what is between its tags, in `place`: each character of
    /// its text and of its CDATA, and each tag, comment and instruction
    /// within it as it is written.
    pub(crate) fn pieces(&self, text: &str, place: usize) -> Vec<Piece> {
        let inner = self.inner();
        let content = text.get(inner.clone()).unwrap_or_default();
        let mut pieces = Vec::new();
        let mut at = 0;
        let mut push = |from: usize, to: usize, said: String| {
            pieces.push(Piece {
                at: inner.start + from..inner.start + to,
                text: said,
                place,
            });
        };
        while let Some(rest) = content.get(at..).filter(|rest| !rest.is_empty()) {
            if let Some(data) = rest.strip_prefix("<![CDATA[") {
                let length = data.find("]]>").unwrap_or(data.len());
                let mut inside = at + 9;
                for char in data.get(..length).unwrap_or_default().chars() {
                    push(inside, inside + char.len_utf8(), char.to_string());
                    inside += char.len_utf8();
                }
                at = inside + 3;
            } else if rest.starts_with('<') {
                let length = markup(rest).unwrap_or(rest.len());
                push(
                    at,
                    at + length,
                    rest.get(..length).unwrap_or_default().to_owned(),
                );
                at += length;
            } else {
                let (length, char) = character(rest).unwrap_or((rest.len(), '\u{fffd}'));
                push(at, at + length, char.to_string());
                at += length;
            }
        }
        pieces
    }
}

/// How long the comment, instruction or tag at the start of `text` is.
fn markup(text: &str) -> Option<usize> {
    for (open, close) in [("<!--", "-->"), ("<?", "?>")] {
        if let Some(rest) = text.strip_prefix(open) {
            return Some(open.len() + rest.find(close)? + close.len());
        }
    }
    let mut quote = None;
    for (at, char) in text.char_indices() {
        match (quote, char) {
            (None, '"' | '\'') => quote = Some(char),
            (Some(open), _) if open == char => quote = None,
            (None, '>') => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// The character the text starts with, and how long it is written: an entity
/// is one, and so is a line's end, which XML reads as `\n`.
fn character(text: &str) -> Option<(usize, char)> {
    if text.starts_with("\r\n") {
        return Some((2, '\n'));
    }
    let first = text.chars().next()?;
    match first {
        '\r' => Some((1, '\n')),
        '&' => {
            let end = text.get(..12).unwrap_or(text).find(';')?;
            let name = text.get(1..end)?;
            let char = match name {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix('x') {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => number.parse(),
                    };
                    char::from_u32(code.ok()?).filter(|char| *char != '\0')?
                }
            };
            Some((end + 1, char))
        }
        _ => Some((first.len_utf8(), first)),
    }
}

/// `text` written as XML's character data, with a line's end as `line`, and
/// `>` escaped too where `greater` says so. A tag `markup` accepts is kept as
/// it is.
pub(crate) fn escape(
    text: &str,
    line: &str,
    greater: bool,
    markup: impl Fn(&str) -> bool,
) -> String {
    let mut escaped = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(rest) = text.get(at..).filter(|rest| !rest.is_empty()) {
        if rest.starts_with('<')
            && let Some(length) = self::markup(rest)
            && let Some(tag) = rest.get(..length)
            && markup(tag)
        {
            escaped.push_str(tag);
            at += length;
            continue;
        }
        let char = rest.chars().next().unwrap_or_default();
        match char {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' if greater || escaped.ends_with("]]") => escaped.push_str("&gt;"),
            '\n' => escaped.push_str(line),
            '\r' => escaped.push_str("&#13;"),
            _ => escaped.push(char),
        }
        at += char.len_utf8();
    }
    escaped
}

/// `text` written as an attribute's value between `"`.
pub(crate) fn attribute(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// The root element of a document.
pub(crate) fn parse(text: &str) -> Result<Element, Error> {
    let mut reader = Reader {
        text,
        at: 0,
        open: Vec::new(),
        root: None,
    };
    reader.document()?;
    reader
        .root
        .ok_or_else(|| Error::at(text, text.len(), "there is no element"))
}

struct Reader<'t> {
    text: &'t str,
    at: usize,
    /// The elements whose end tag is still to come, the innermost last.
    open: Vec<Element>,
    root: Option<Element>,
}

impl Reader<'_> {
    fn wrong(&self, what: &str) -> Error {
        Error::at(self.text, self.at, what)
    }

    fn rest(&self) -> &str {
        self.text.get(self.at..).unwrap_or_default()
    }

    fn document(&mut self) -> Result<(), Error> {
        if self.rest().starts_with('\u{feff}') {
            self.at += '\u{feff}'.len_utf8();
        }
        while !self.rest().is_empty() {
            let rest = self.rest();
            if rest.starts_with("<!--") || rest.starts_with("<?") {
                let length = markup(rest).ok_or_else(|| self.wrong("a comment has no end"))?;
                self.at += length;
            } else if let Some(data) = rest.strip_prefix("<![CDATA[") {
                if self.open.is_empty() {
                    return Err(self.wrong("CDATA is outside the root"));
                }
                let length = data
                    .find("]]>")
                    .ok_or_else(|| self.wrong("CDATA has no end"))?;
                self.at += 9 + length + 3;
            } else if rest.starts_with("<!") {
                return Err(self.wrong("a DTD is not read, nor what it declares"));
            } else if rest.starts_with("</") {
                self.end()?;
            } else if rest.starts_with('<') {
                self.start()?;
            } else {
                self.characters()?;
            }
        }
        if self.open.is_empty() {
            Ok(())
        } else {
            Err(self.wrong("an element has no end tag"))
        }
    }

    /// Text up to the next `<`, which must be in the root unless it is space.
    fn characters(&mut self) -> Result<(), Error> {
        let rest = self.rest();
        let length = rest.find('<').unwrap_or(rest.len());
        let characters = rest.get(..length).unwrap_or_default();
        if self.open.is_empty() && !characters.trim().is_empty() {
            return Err(self.wrong("there is text outside the root"));
        }
        if characters.contains("]]>") {
            return Err(self.wrong("text has `]]>`"));
        }
        let mut at = 0;
        while let Some(rest) = characters.get(at..).filter(|rest| !rest.is_empty()) {
            let (length, _) = character(rest)
                .ok_or_else(|| Error::at(self.text, self.at + at, "an entity is not XML's own"))?;
            at += length;
        }
        self.at += length;
        Ok(())
    }

    /// The name at the start of what is left.
    fn name(&mut self) -> Result<Range<usize>, Error> {
        let rest = self.rest();
        let length = rest
            .find(|char: char| char.is_whitespace() || "/>=<\"'".contains(char))
            .unwrap_or(rest.len());
        if length == 0 {
            return Err(self.wrong("a name is missing"));
        }
        let name = self.at..self.at + length;
        self.at += length;
        Ok(name)
    }

    fn space(&mut self) -> bool {
        let rest = self.rest();
        let length = rest.len() - rest.trim_start().len();
        self.at += length;
        length > 0
    }

    fn start(&mut self) -> Result<(), Error> {
        let from = self.at;
        if self.open.is_empty() && self.root.is_some() {
            return Err(self.wrong("there is a second root"));
        }
        self.at += 1;
        let name = self.name()?;
        let mut attributes = Vec::new();
        loop {
            let spaced = self.space();
            let rest = self.rest();
            let empty = rest.starts_with("/>");
            if empty || rest.starts_with('>') {
                self.at += if empty { 2 } else { 1 };
                let element = Element {
                    name,
                    start: from..self.at,
                    end: None,
                    attributes,
                    children: Vec::new(),
                };
                if empty {
                    self.close(element);
                } else if self.open.len() < DEEPEST {
                    self.open.push(element);
                } else {
                    return Err(Error::at(self.text, from, "elements are nested too deep"));
                }
                return Ok(());
            }
            if !spaced {
                return Err(self.wrong("a tag has no end"));
            }
            attributes.push(self.attribute()?);
        }
    }

    fn attribute(&mut self) -> Result<Attribute, Error> {
        let name = self.name()?;
        self.space();
        if !self.rest().starts_with('=') {
            return Err(self.wrong("an attribute has no value"));
        }
        self.at += 1;
        self.space();
        let quote = self
            .rest()
            .chars()
            .next()
            .filter(|quote| *quote == '"' || *quote == '\'')
            .ok_or_else(|| self.wrong("a value has no quotes"))?;
        self.at += 1;
        let rest = self.rest();
        let length = rest
            .find(quote)
            .ok_or_else(|| self.wrong("a value has no end"))?;
        let value = rest.get(..length).unwrap_or_default();
        if value.contains('<') {
            return Err(self.wrong("a value has `<`"));
        }
        let mut decoded = String::new();
        let mut at = 0;
        while let Some(rest) = value.get(at..).filter(|rest| !rest.is_empty()) {
            let (length, char) = character(rest)
                .ok_or_else(|| Error::at(self.text, self.at + at, "an entity is not XML's own"))?;
            decoded.push(char);
            at += length;
        }
        let range = self.at..self.at + length;
        self.at += length + 1;
        Ok(Attribute {
            name,
            value: range,
            decoded,
        })
    }

    fn end(&mut self) -> Result<(), Error> {
        let from = self.at;
        self.at += 2;
        let name = self.name()?;
        self.space();
        if !self.rest().starts_with('>') {
            return Err(self.wrong("an end tag has no `>`"));
        }
        self.at += 1;
        let mut element = self
            .open
            .pop()
            .ok_or_else(|| Error::at(self.text, from, "an end tag has no start"))?;
        if self.text.get(name) != self.text.get(element.name.clone()) {
            return Err(Error::at(
                self.text,
                from,
                "an end tag is not its element's",
            ));
        }
        element.end = Some(from..self.at);
        self.close(element);
        Ok(())
    }

    /// Puts a whole element in its parent, or makes it the root.
    fn close(&mut self, element: Element) {
        match self.open.last_mut() {
            Some(parent) => parent.children.push(element),
            None => self.root = Some(element),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong(text: &str) -> String {
        parse(text).expect_err("it is no XML").to_string()
    }

    #[test]
    fn a_document_is_its_root_and_what_is_in_it() {
        let text = "\u{feff}<?xml version=\"1.0\"?>\n<!-- a -->\n<a x='1 &amp; 2' y = \"&#65;\">\
                    t<b/><![CDATA[<c>]]><?p?><!--d--></a>\n";
        let root = parse(text).expect("it is XML");
        assert_eq!(root.local(text), "a");
        assert_eq!(root.value(text, "x"), Some("1 & 2"));
        assert_eq!(root.value(text, "y"), Some("A"));
        assert_eq!(root.value(text, "z"), None);
        let b = root.child(text, "b").expect("it has a `b`");
        assert_eq!(text.get(b.whole()), Some("<b/>"));
        assert_eq!(b.inner(), b.start.end - 2..b.start.end - 2);
        let pieces: Vec<String> = root
            .pieces(text, 0)
            .into_iter()
            .map(|piece| piece.text)
            .collect();
        assert_eq!(pieces, ["t", "<b/>", "<", "c", ">", "<?p?>", "<!--d-->"]);
        assert_eq!(root.child(text, "c"), None);
    }

    #[test]
    fn a_prefix_is_not_part_of_the_local_name() {
        let text = "<x:a xmlns:x='u'><x:b></x:b></x:a>";
        let root = parse(text).expect("it is XML");
        assert_eq!(root.local(text), "a");
        assert_eq!(root.child(text, "b").map(|b| b.local(text)), Some("b"));
    }

    #[test]
    fn text_is_read_as_xml_reads_it() {
        let text = "<a>&lt;&gt;&amp;&quot;&apos;&#x263A;\r\n\r&#9;</a>";
        let root = parse(text).expect("it is XML");
        let read: String = root
            .pieces(text, 0)
            .into_iter()
            .map(|piece| piece.text)
            .collect();
        assert_eq!(read, "<>&\"'\u{263a}\n\n\t");
    }

    #[test]
    fn what_is_written_is_read_back() {
        let markup = |tag: &str| tag.starts_with("<x");
        assert_eq!(
            escape("a<x id=\">\"/>&<b>]]>\n\r", "\r\n", false, markup),
            "a<x id=\">\"/>&amp;&lt;b>]]&gt;\r\n&#13;"
        );
        assert_eq!(escape("<b>", "\n", true, markup), "&lt;b&gt;");
        assert_eq!(escape("<x", "\n", true, markup), "&lt;x");
        assert_eq!(attribute("a&<\"'"), "a&amp;&lt;&quot;'");
    }

    #[test]
    fn what_is_no_xml_is_an_error() {
        let cases = [
            ("", "line 1: there is no element"),
            (
                "<!DOCTYPE a []><a/>",
                "line 1: a DTD is not read, nor what it declares",
            ),
            ("<a>&nbsp;</a>", "line 1: an entity is not XML's own"),
            ("<a>&#0;</a>", "line 1: an entity is not XML's own"),
            ("<a>&#xZZ;</a>", "line 1: an entity is not XML's own"),
            ("<a x='&foo;'/>", "line 1: an entity is not XML's own"),
            ("<a/>\n<b/>", "line 2: there is a second root"),
            ("t<a/>", "line 1: there is text outside the root"),
            ("<a>]]></a>", "line 1: text has `]]>`"),
            ("<![CDATA[x]]><a/>", "line 1: CDATA is outside the root"),
            ("<a><![CDATA[x</a>", "line 1: CDATA has no end"),
            ("<!-- a", "line 1: a comment has no end"),
            ("<a>", "line 1: an element has no end tag"),
            ("<a></b>", "line 1: an end tag is not its element's"),
            ("</a>", "line 1: an end tag has no start"),
            ("<a></a x>", "line 1: an end tag has no `>`"),
            ("<>", "line 1: a name is missing"),
            ("<a x='1'y='2'/>", "line 1: a tag has no end"),
            ("<a x/>", "line 1: an attribute has no value"),
            ("<a x=1/>", "line 1: a value has no quotes"),
            ("<a x='1/>", "line 1: a value has no end"),
            ("<a x='<'/>", "line 1: a value has `<`"),
        ];
        for (text, error) in cases {
            assert_eq!(wrong(text), error, "{text}");
        }
    }

    #[test]
    fn elements_are_nested_no_deeper_than_the_stack_allows() {
        let nested = |depth: usize| format!("{}<b/>{}", "<a>".repeat(depth), "</a>".repeat(depth));
        let deepest = parse(&nested(DEEPEST)).expect("it is deep enough");
        let mut inner = &deepest;
        for _ in 1..DEEPEST {
            inner = &inner.children[0];
        }
        assert_eq!(inner.children.len(), 1);
        assert_eq!(
            wrong(&nested(DEEPEST + 1)),
            "line 1: elements are nested too deep"
        );
        assert_eq!(
            wrong(&nested(1_000_000)),
            "line 1: elements are nested too deep"
        );
    }
}
