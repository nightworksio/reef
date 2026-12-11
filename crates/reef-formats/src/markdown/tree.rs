//! The segments of a Markdown document, from the tree `markdown-rs` reads.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use lunarlight_markdown::mdast::Node;
use lunarlight_markdown::{Document, Language, Limits, Options};

use crate::Error;
use crate::front::{self, Matter};
use crate::segment::{self, Part, Prefix, Segment};

/// The largest document that is read, in bytes. A page is tens of kilobytes,
/// and a whole book in one file a few megabytes.
const LARGEST: usize = 4 * 1024 * 1024;

/// The longest `{#id}` that is read as one, in bytes. It is in the key of each
/// block of its section.
const LONGEST: usize = 200;

/// Every segment of `text`, in order. `mdx` reads it as MDX, and `fields` are
/// the fields of its front matter that are translated.
pub(crate) fn segments(text: &str, mdx: bool, fields: &[String]) -> Result<Vec<Segment>, Error> {
    let mut segments = Vec::new();
    let document = parse(text, mdx)?;
    if let Some(found) = document.front_matter() {
        let matter = match found.language() {
            Language::Yaml => Matter::Yaml,
            Language::Toml => Matter::Toml,
        };
        segments.extend(front::fields(text, matter, found.inner(), fields)?);
    }
    let root = document.tree();
    let mut tree = Tree {
        text,
        hard: first_break(text, root).unwrap_or("\\").into(),
        segments,
        section: "0".to_owned(),
        headings: 0,
        number: 0,
        labels: BTreeSet::new(),
    };
    tree.block(root);
    Ok(tree.segments)
}

/// The tree of `text`, and where its front matter is.
///
/// `lunarlight-markdown` refuses each document `markdown-rs` would end the
/// process on.
fn parse(text: &str, mdx: bool) -> Result<Document, Error> {
    let options = Options::new()
        .gfm()
        .front_matter()
        .limits(Limits::default().bytes(LARGEST));
    let options = if mdx { options.mdx() } else { options };
    lunarlight_markdown::parse(text, &options).map_err(|error| {
        let what = match error.rule() {
            Some(rule) => format!("{} ({rule})", error.reason()),
            None => error.reason().to_string(),
        };
        Error::at(text, error.at(), what)
    })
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

/// Those of `nodes`, the children of one node and so in their order, that are
/// in `within`, at least in part.
fn inside<'n>(nodes: &'n [Node], within: &Range<usize>) -> &'n [Node] {
    let place = |node: &Node| span(node).unwrap_or_default();
    let from = nodes.partition_point(|node| place(node).end <= within.start);
    let nodes = nodes.get(from..).unwrap_or_default();
    let to = nodes.partition_point(|node| place(node).start < within.end);
    nodes.get(..to).unwrap_or_default()
}

/// The children of `node`.
fn children(node: &Node) -> &[Node] {
    node.children().map(Vec::as_slice).unwrap_or_default()
}

struct Tree<'t> {
    text: &'t str,
    /// How a hard break is written where a block has none of its own.
    hard: Arc<str>,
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
            _ => children(node).iter().for_each(|child| self.block(child)),
        }
    }

    fn heading(&mut self, node: &Node) {
        self.headings += 1;
        self.number = 0;
        let end = children(node).last().and_then(span);
        let end = end.map_or(0, |span| span.end);
        let start = span(node).unwrap_or_default().start;
        let (end, label) = explicit(self.text, start..end);
        self.section = match label {
            Some(label) if self.labels.insert(label.to_owned()) => format!("#{label}"),
            _ => self.headings.to_string(),
        };
        self.unit(node, self.section.clone(), 0..end);
    }

    /// The block `node` as a segment, within `within`.
    fn unit(&mut self, node: &Node, key: String, within: Range<usize>) {
        // A paragraph may have many runs, so none looks at the children of
        // the others.
        let children = inside(children(node), &within);
        let (Some(first), Some(last)) = (
            children.first().and_then(span),
            children.last().and_then(span),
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
        let segment = Segment::prose(key, range, &inline.parts, Prefix::Quote, hard);
        self.segments.push(segment);
    }
}

/// Where the text of the heading at `heading` ends before an explicit `{#id}`,
/// or `[#id]` as Nextra writes it, and the id.
fn explicit(text: &str, heading: Range<usize>) -> (usize, Option<&str>) {
    let written = text.get(heading.clone()).unwrap_or_default().trim_end();
    let found = [("{#", '}'), ("[#", ']')]
        .into_iter()
        .find_map(|(open, close)| {
            let (before, id) = written.strip_suffix(close)?.rsplit_once(open)?;
            let fits = |char: char| char.is_alphanumeric() || "-_:.".contains(char);
            let length = (1..=LONGEST).contains(&id.len());
            (length && id.chars().all(fits)).then_some((before, id))
        });
    match found {
        Some((before, id)) => (heading.start + before.trim_end().len(), Some(id)),
        None => (heading.end, None),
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
    hard: Option<Arc<str>>,
}

impl Inline<'_> {
    fn node(&mut self, node: &Node) {
        let range = span(node).unwrap_or_default();
        let range = range.start.max(self.start)..range.end.min(self.end);
        let raw = self.text.get(range.clone()).unwrap_or_default();
        match node {
            Node::Text(_) => self.raw(range),
            Node::Break(_) => {
                let marker = raw.trim_end_matches(['\n', '\r']);
                self.hard.get_or_insert_with(|| marker.into());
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
        let children = children(node);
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
        for child in inside(children, &(self.start..self.end)) {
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
        let children = children(node);
        let open = children
            .first()
            .and_then(span)
            .map_or(range.start + 1, |span| span.start);
        let close = children.last().and_then(span).map_or(open, |span| span.end);
        self.raw(range.start..open);
        for child in inside(children, &(self.start..self.end)) {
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
        let children = children(node);
        let open = children
            .first()
            .and_then(span)
            .map_or(range.start + 1, |span| span.start);
        let close = children.last().and_then(span).map_or(open, |span| span.end);
        self.raw(range.start..open);
        for child in inside(children, &(self.start..self.end)) {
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
