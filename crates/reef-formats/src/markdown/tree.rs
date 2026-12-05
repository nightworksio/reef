//! The segments of a Markdown document, from the tree `markdown-rs` reads.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;

use markdown::mdast::Node;
use markdown::message::Place;
use markdown::{Constructs, MdxSignal, ParseOptions, to_mdast};

use crate::Error;
use crate::front::{self, Matter};
use crate::segment::{self, Lines, Part, Segment};

/// Every segment of `text`, in order. `mdx` reads it as MDX, and `fields` are
/// the fields of its front matter that are translated.
pub(crate) fn segments(text: &str, mdx: bool, fields: &[String]) -> Result<Vec<Segment>, Error> {
    let mut segments = Vec::new();
    // The front matter is found here, and not by `markdown-rs`, which ends
    // the process on a list after a `---` that is never closed. It is read
    // as blank lines of the same length, so every offset holds.
    let mut blanked = Cow::Borrowed(text);
    if let Some((matter, whole, inner)) = front_matter(text) {
        segments.extend(front::fields(text, matter, inner, fields)?);
        let blank: String = text
            .get(whole.clone())
            .unwrap_or_default()
            .bytes()
            .map(|byte| {
                if matches!(byte, b'\n' | b'\r') {
                    char::from(byte)
                } else {
                    ' '
                }
            })
            .collect();
        blanked = Cow::Owned(format!(
            "{blank}{}",
            text.get(whole.end..).unwrap_or_default()
        ));
    }
    if mdx {
        crossing(text, &blanked)?;
    }
    let root = parse(text, &blanked, &options(mdx))?;
    let mut tree = Tree {
        text,
        hard: first_break(text, &root).unwrap_or("\\").to_owned(),
        segments,
        section: "0".to_owned(),
        headings: 0,
        number: 0,
        labels: BTreeSet::new(),
    };
    tree.block(&root);
    Ok(tree.segments)
}

/// The front matter at the start of `text`: what it is written in, all of
/// it, and what is between its fences. A fence is `---` for YAML and `+++`
/// for TOML, alone on its line, and the same one closes it.
fn front_matter(text: &str) -> Option<(Matter, Range<usize>, Range<usize>)> {
    let mut lines = text.split_inclusive('\n').scan(0, |start, line| {
        let at = *start;
        *start += line.len();
        Some((at, line))
    });
    let (_, first) = lines.next()?;
    let fence = first.trim_end();
    let matter = match fence {
        "---" => Matter::Yaml,
        "+++" => Matter::Toml,
        _ => return None,
    };
    let inner = first.len();
    let (close, line) = lines.find(|(_, line)| line.trim_end() == fence)?;
    let end = close + line.trim_end_matches(['\n', '\r']).len();
    // What is between them, without the line end before the closing one.
    let before = text.get(..close).unwrap_or_default();
    let content = before.strip_suffix('\n').unwrap_or(before);
    let content = content.strip_suffix('\r').unwrap_or(content);
    Some((matter, 0..end, inner..content.len().max(inner)))
}

/// The tree of `blanked`, the text with its front matter blank, or what is
/// wrong with `text`.
fn parse(text: &str, blanked: &str, options: &ParseOptions) -> Result<Node, Error> {
    to_mdast(blanked, options).map_err(|message| {
        let at = message.place.as_deref().map_or(0, |place| match place {
            Place::Position(position) => position.start.offset,
            Place::Point(point) => point.offset,
        });
        Error::at(text, at, message.reason)
    })
}

/// A JSX tag that is on one side of a link's bracket, and its other tag on
/// the other, is an error. `markdown-rs` ends the process on it, so it is
/// looked for first: in the text read without links, where each element is,
/// and in the text read without JSX, where each link and its text are.
fn crossing(text: &str, blanked: &str) -> Result<(), Error> {
    let mut options = options(true);
    let constructs = options.constructs.clone();
    options.constructs = Constructs {
        label_start_image: false,
        label_start_link: false,
        label_end: false,
        ..constructs.clone()
    };
    let mut elements = Vec::new();
    within(&parse(text, blanked, &options)?, &mut |node| {
        if let (Node::MdxJsxTextElement(_), Some(range)) = (node, span(node)) {
            elements.push(range);
        }
    });
    options.constructs = Constructs {
        mdx_jsx_text: false,
        ..constructs
    };
    let mut links = Vec::new();
    within(&parse(text, blanked, &options)?, &mut |node| {
        let range = span(node).unwrap_or_default();
        let children = node.children().map(Vec::as_slice).unwrap_or_default();
        let written = blanked.get(range.clone()).unwrap_or_default();
        let label = match node {
            Node::Link(_) | Node::LinkReference(_) => {
                let end = children
                    .last()
                    .and_then(span)
                    .map_or(range.start + 1, |last| last.end);
                Some(end + 1)
            }
            Node::Image(_) | Node::ImageReference(_) => {
                Some(range.start + 3 + description(written))
            }
            _ => None,
        };
        if let Some(label) = label {
            links.push(range.clone());
            links.push(range.start..label);
        }
    });
    let across = |element: &Range<usize>, link: &Range<usize>| {
        (element.start < link.start && link.start < element.end && element.end < link.end)
            || (link.start < element.start && element.start < link.end && link.end < element.end)
    };
    for element in &elements {
        if links.iter().any(|link| across(element, link)) {
            return Err(Error::at(
                text,
                element.start,
                "a JSX element starts on one side of a link's bracket and ends on the other",
            ));
        }
    }
    Ok(())
}

/// Calls `each` with `node` and every node within it.
fn within(node: &Node, each: &mut dyn FnMut(&Node)) {
    each(node);
    for child in node.children().into_iter().flatten() {
        within(child, each);
    }
}

/// `CommonMark` with GitHub's additions, or MDX.
fn options(mdx: bool) -> ParseOptions {
    let gfm = Constructs::gfm();
    if !mdx {
        return ParseOptions {
            constructs: gfm,
            ..ParseOptions::gfm()
        };
    }
    ParseOptions {
        constructs: Constructs {
            autolink: false,
            code_indented: false,
            html_flow: false,
            html_text: false,
            mdx_esm: true,
            mdx_expression_flow: true,
            mdx_expression_text: true,
            mdx_jsx_flow: true,
            mdx_jsx_text: true,
            ..gfm
        },
        mdx_esm_parse: Some(Box::new(esm)),
        ..ParseOptions::gfm()
    }
}

/// Whether an import or export is whole: its brackets are closed, and it is
/// not within a string or a comment. Nothing else of it is read: it is kept
/// as it is.
fn esm(code: &str) -> MdxSignal {
    let mut depth = 0_i64;
    // What ends the string or the comment the code is in.
    let mut until: Option<&str> = None;
    let mut at = 0;
    while let Some(rest) = code.get(at..).filter(|rest| !rest.is_empty()) {
        let step = |rest: &str| rest.chars().next().map_or(1, char::len_utf8);
        match until {
            Some(end) if rest.starts_with(end) => {
                until = None;
                at += end.len();
                continue;
            }
            Some("\n" | "*/") => {}
            // The character after a backslash, and the backslash below.
            Some(_) if rest.starts_with('\\') => at += step(rest.get(1..).unwrap_or("x")),
            Some(_) => {}
            None => {
                until = ["//", "/*", "\"", "'", "`"]
                    .into_iter()
                    .find(|start| rest.starts_with(start))
                    .map(|start| match start {
                        "//" => "\n",
                        "/*" => "*/",
                        quote => quote,
                    });
                match rest.chars().next() {
                    Some('(' | '[' | '{') => depth += 1,
                    Some(')' | ']' | '}') => depth -= 1,
                    _ => {}
                }
            }
        }
        at += step(rest);
    }
    if depth > 0 || until.is_some_and(|until| until != "\n") {
        let more = || Box::new(String::new());
        MdxSignal::Eof("the import or export goes on".to_owned(), more(), more())
    } else {
        MdxSignal::Ok
    }
}

/// Where a node is written.
fn span(node: &Node) -> Option<Range<usize>> {
    node.position()
        .map(|position| position.start.offset..position.end.offset)
}

/// How the document's first hard break is written, without its line end.
fn first_break<'t>(text: &'t str, node: &Node) -> Option<&'t str> {
    if let Node::Break(_) = node {
        let raw = text.get(span(node)?)?;
        return Some(raw.trim_end_matches(['\n', '\r']));
    }
    node.children()?
        .iter()
        .find_map(|child| first_break(text, child))
}

struct Tree<'t> {
    text: &'t str,
    /// How a hard break is written where a block has none of its own.
    hard: String,
    segments: Vec<Segment>,
    /// The key of the section the blocks are in.
    section: String,
    headings: usize,
    /// The blocks of the section so far.
    number: usize,
    /// The explicit ids of the headings so far.
    labels: BTreeSet<String>,
}

impl Tree<'_> {
    fn block(&mut self, node: &Node) {
        match node {
            Node::Heading(_) => self.heading(node),
            Node::Paragraph(_) => {
                for run in runs(self.text, span(node).unwrap_or_default()) {
                    self.number += 1;
                    let key = format!("{}.{}", self.section, self.number);
                    self.unit(node, key, run);
                }
            }
            Node::TableCell(_) => {
                self.number += 1;
                let key = format!("{}.{}", self.section, self.number);
                self.unit(node, key, 0..usize::MAX);
            }
            _ => node
                .children()
                .into_iter()
                .flatten()
                .for_each(|child| self.block(child)),
        }
    }

    fn heading(&mut self, node: &Node) {
        self.headings += 1;
        self.number = 0;
        let end = node
            .children()
            .and_then(|children| span(children.last()?))
            .map_or(0, |span| span.end);
        let (end, label) = explicit(self.text, end);
        self.section = match label {
            Some(label) if self.labels.insert(label.to_owned()) => format!("#{label}"),
            _ => self.headings.to_string(),
        };
        self.unit(node, self.section.clone(), 0..end);
    }

    /// The block `node` as a segment, within `within`.
    fn unit(&mut self, node: &Node, key: String, within: Range<usize>) {
        let children: Vec<&Node> = node
            .children()
            .into_iter()
            .flatten()
            .filter(|child| {
                span(child).is_some_and(|span| span.start < within.end && span.end > within.start)
            })
            .collect();
        let (Some(first), Some(last)) = (
            children.first().and_then(|child| span(child)),
            children.last().and_then(|child| span(child)),
        ) else {
            return;
        };
        let range = first.start.max(within.start)..last.end.min(within.end);
        let mut inline = Inline {
            text: self.text,
            start: range.start,
            end: range.end,
            parts: Vec::new(),
            starting: false,
            hard: None,
        };
        for child in children {
            inline.node(child);
        }
        let hard = inline.hard.unwrap_or_else(|| self.hard.clone());
        let prefix = |line: &str| line.len() - line.trim_start_matches([' ', '\t', '>']).len();
        let lines = Lines::of(self.text, &range, &inline.parts, &prefix, &hard);
        self.segments
            .push(Segment::prose(key, range, &inline.parts, lines));
    }
}

/// Where a heading's text ends before an explicit `{#id}`, or `[#id]` as
/// Nextra writes it, and the id.
fn explicit(text: &str, end: usize) -> (usize, Option<&str>) {
    let before = text.get(..end).unwrap_or_default().trim_end();
    let found = [("{#", '}'), ("[#", ']')]
        .into_iter()
        .find_map(|(open, close)| {
            let before = before.strip_suffix(close)?;
            let at = before.rfind(open)?;
            let id = before.get(at + 2..)?;
            let fits = |char: char| char.is_alphanumeric() || "-_:.".contains(char);
            (!id.is_empty() && id.chars().all(fits)).then_some((at, id))
        });
    match found {
        Some((open, id)) => {
            let text_end = text.get(..open).unwrap_or_default().trim_end().len();
            (text_end, Some(id))
        }
        None => (end, None),
    }
}

/// The runs of text in the paragraph at `span`, between the lines that open
/// or close a container (`::: tip`, `:::note[Title]`, `:::`) or bring in a
/// file (`<<< @/file.js`), as `VitePress` and Docusaurus write them. Those are
/// kept, but for a container's title, which is a run of its own.
fn runs(text: &str, span: Range<usize>) -> Vec<Range<usize>> {
    let mut runs = Vec::new();
    let mut run: Option<Range<usize>> = None;
    let mut start = span.start;
    let written = text.get(span.clone()).unwrap_or_default();
    for line in written.split_inclusive('\n') {
        let from = start + (line.len() - line.trim_start_matches([' ', '\t', '>']).len());
        let to = start + line.trim_end().len();
        start += line.len();
        let content = text.get(from..to).unwrap_or_default();
        if content.starts_with("<<<") {
            runs.extend(run.take());
        } else if content.starts_with(":::") {
            runs.extend(run.take());
            runs.extend(title(content).map(|title| from + title.start..from + title.end));
        } else {
            run = Some(run.map_or(from, |run| run.start)..to);
        }
    }
    runs.extend(run);
    runs
}

/// Where the title is on the line that opens a container: after its colons
/// and its kind, or between brackets after them.
fn title(line: &str) -> Option<Range<usize>> {
    let after = line.trim_start_matches(':').trim_start();
    let kind = after.len()
        - after
            .trim_start_matches(|char: char| char.is_alphanumeric() || "-_".contains(char))
            .len();
    let rest = after.get(kind..)?;
    let at = line.len() - rest.len();
    let (at, title) = match rest
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        Some(inside) => (at + 1, inside),
        None if rest.starts_with(['{', '[']) => return None,
        None => (
            at + (rest.len() - rest.trim_start().len()),
            rest.trim_start(),
        ),
    };
    let title = title.trim_end();
    (!title.is_empty()).then_some(at..at + title.len())
}

/// The parts of a block's text, as they are read.
struct Inline<'t> {
    text: &'t str,
    /// Where the block's text starts and ends.
    start: usize,
    end: usize,
    parts: Vec<Part>,
    /// Whether the next text starts a line, after what starts the lines of
    /// the block.
    starting: bool,
    /// How the block's first hard break is written.
    hard: Option<String>,
}

impl Inline<'_> {
    fn node(&mut self, node: &Node) {
        let range = span(node).unwrap_or_default();
        if range.start >= self.end || range.end <= self.start {
            return;
        }
        let range = range.start.max(self.start)..range.end.min(self.end);
        let raw = self.text.get(range.clone()).unwrap_or_default();
        match node {
            Node::Text(_) => self.raw(range),
            Node::Break(_) => {
                let marker = raw.trim_end_matches(['\n', '\r']);
                self.hard.get_or_insert_with(|| marker.to_owned());
                self.parts.push(Part::Hard);
                self.starting = true;
            }
            Node::Emphasis(_) | Node::Strong(_) | Node::Delete(_) => {
                self.around(node, range, false);
            }
            Node::MdxJsxTextElement(_) => self.around(node, range, true),
            Node::Link(_) if raw.starts_with('[') => self.link(node, range),
            Node::LinkReference(_) => self.reference(node, range),
            Node::Image(_) | Node::ImageReference(_) => self.image(node, range),
            _ => self.kept(range),
        }
    }

    fn kept(&mut self, range: Range<usize>) {
        let raw = self.text.get(range).unwrap_or_default();
        self.parts.push(Part::Kept(raw.to_owned()));
        self.starting = false;
    }

    /// Text as it is written, with each line's end a space and what starts
    /// the next line left out.
    fn raw(&mut self, range: Range<usize>) {
        let raw = self.text.get(range).unwrap_or_default();
        for line in raw.split_inclusive('\n') {
            let line = if self.starting {
                line.trim_start_matches([' ', '\t', '>'])
            } else {
                line
            };
            if let Some(content) = line.strip_suffix('\n') {
                let content = content.trim_end_matches(['\r', ' ', '\t']);
                segment::text(&mut self.parts, content);
                self.parts.push(Part::Soft);
                self.starting = true;
            } else {
                segment::text(&mut self.parts, line);
                self.starting = self.starting && line.is_empty();
            }
        }
    }

    /// What is around the children of `node`: text, as emphasis is, or kept,
    /// as a JSX element's tags are.
    fn around(&mut self, node: &Node, range: Range<usize>, kept: bool) {
        let children = node.children().map(Vec::as_slice).unwrap_or_default();
        let inner = children
            .first()
            .and_then(span)
            .zip(children.last().and_then(span));
        let Some((first, last)) = inner else {
            return self.kept(range);
        };
        let (open, close) = (range.start..first.start, last.end.min(self.end)..range.end);
        if kept {
            self.kept(open);
        } else {
            self.raw(open);
        }
        for child in children {
            self.node(child);
        }
        if kept {
            self.kept(close);
        } else {
            self.raw(close);
        }
    }

    /// The text between a link's brackets, and its address and title.
    fn link(&mut self, node: &Node, range: Range<usize>) {
        let children = node.children().map(Vec::as_slice).unwrap_or_default();
        let open = children
            .first()
            .and_then(span)
            .map_or(range.start + 1, |span| span.start);
        let close = children.last().and_then(span).map_or(open, |span| span.end);
        self.raw(range.start..open);
        for child in children {
            self.node(child);
        }
        self.destination(close..range.end);
    }

    /// `](address "title")`, with the address kept.
    fn destination(&mut self, range: Range<usize>) {
        let tail = self.text.get(range.clone()).unwrap_or_default();
        let opens = tail.find("](").map_or(0, |at| at + 2);
        let after = range.start + opens;
        let rest = tail.get(opens..).unwrap_or_default();
        let start = after + (rest.len() - rest.trim_start().len());
        let written = self.text.get(start..range.end).unwrap_or_default();
        let length = address(written);
        self.raw(range.start..start);
        if length > 0 {
            self.kept(start..start + length);
        }
        self.raw(start + length..range.end);
    }

    /// The text of a link by reference, and its label, which the message
    /// always names: `[text][{1}]`.
    fn reference(&mut self, node: &Node, range: Range<usize>) {
        let children = node.children().map(Vec::as_slice).unwrap_or_default();
        let open = children
            .first()
            .and_then(span)
            .map_or(range.start + 1, |span| span.start);
        let close = children.last().and_then(span).map_or(open, |span| span.end);
        self.raw(range.start..open);
        for child in children {
            self.node(child);
        }
        self.label(close..range.end, open..close);
    }

    /// `][label]`, `][]` or `]`, written as `][{n}]` with the label kept. A
    /// label that is the text is the text, as it is written.
    fn label(&mut self, tail: Range<usize>, text: Range<usize>) {
        let written = self.text.get(tail.clone()).unwrap_or_default();
        let label = match written
            .strip_prefix("][")
            .and_then(|rest| rest.strip_suffix(']'))
        {
            Some(label) if !label.is_empty() => tail.start + 2..tail.end - 1,
            _ => text,
        };
        segment::text(&mut self.parts, "][");
        self.kept(label);
        segment::text(&mut self.parts, "]");
    }

    /// `![description](address "title")` or `![description][label]`.
    fn image(&mut self, node: &Node, range: Range<usize>) {
        let raw = self.text.get(range.clone()).unwrap_or_default();
        let length = description(raw);
        let (open, close) = (range.start + 2, range.start + 2 + length);
        self.raw(range.start..open);
        self.raw(open..close);
        if let Node::ImageReference(_) = node {
            self.label(close..range.end, open..close);
        } else {
            self.destination(close..range.end);
        }
    }
}

/// How long an image's description is, in `![description]…`: up to the
/// bracket that closes the first.
fn description(raw: &str) -> usize {
    let inside = raw.get(2..).unwrap_or_default();
    let mut depth = 1_usize;
    let mut escaped = false;
    let close = inside.char_indices().find(|(_, char)| {
        let closes = !escaped && *char == ']' && depth == 1;
        match char {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        closes
    });
    close.map_or(inside.len(), |(at, _)| at)
}

/// How long the address at the start of `written` is: between `<` and `>`,
/// or up to a space or the `)` that closes the link.
fn address(written: &str) -> usize {
    if written.starts_with('<') {
        return written.find('>').map_or(0, |end| end + 1);
    }
    let mut depth = 0_usize;
    let mut escaped = false;
    let end = written.char_indices().find(|(_, char)| {
        let ends = !escaped && ((*char == ')' && depth == 0) || char.is_whitespace());
        match char {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        ends
    });
    end.map_or(written.len(), |(at, _)| at)
}
