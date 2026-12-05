//! Where an element goes in an array, and what goes with it: the space, the
//! comma and the comments around it, as the file writes them.

use super::literal::Quoting;
use super::tree::{Array, Item, Node, Source};
use crate::Edits;

/// The indent of an array within another, where the file shows none.
const UNIT: &str = "    ";

/// How a file is laid out, for what is added to it.
#[derive(Debug)]
pub(super) struct Style {
    /// A line's end.
    line: &'static str,
    /// What one array within another adds to the indent.
    unit: String,
    /// What is between a key and its value.
    arrow: String,
    pub(super) quoting: Quoting,
    /// Whether the last element of an array of several lines has a comma.
    trailing: bool,
}

impl Style {
    pub(super) fn of(text: &str, source: &Source) -> Self {
        let root = &source.root;
        let own = root
            .items
            .iter()
            .find(|item| line_start(text, item.at.start).is_some());
        let around = indent(text, root.at.start);
        let unit = own
            .and_then(|item| indent(text, item.at.start).strip_prefix(around))
            .filter(|unit| !unit.is_empty());
        let arrow = root
            .items
            .iter()
            .find_map(|item| arrow(text, item))
            .map(|(before, after)| {
                let space = |space: &str| if space.is_empty() { "" } else { " " };
                format!("{}=>{}", space(before), space(after))
            });
        let last = root.items.last().filter(|_| own.is_some());
        Self {
            line: if text.contains("\r\n") { "\r\n" } else { "\n" },
            unit: unit.unwrap_or(UNIT).to_owned(),
            arrow: arrow.unwrap_or_else(|| " => ".to_owned()),
            quoting: Quoting::of(
                source
                    .literals
                    .iter()
                    .map(|(quote, text)| (*quote, text.as_str())),
            ),
            trailing: last.is_none_or(|last| comma(text, last.at.end).is_some()),
        }
    }

    /// An element for the names of `path`, the first of which is its key, that
    /// holds `value`. With an indent, the arrays it makes have a line for each
    /// element.
    fn element(
        &self,
        name: &str,
        rest: &[String],
        value: &str,
        indent: Option<&str>,
        arrow: &str,
        long: bool,
    ) -> String {
        let key = self.quoting.quoted(name);
        let Some((next, rest)) = rest.split_first() else {
            return format!("{key}{arrow}{}", self.quoting.quoted(value));
        };
        let (open, close) = if long { ("array(", ")") } else { ("[", "]") };
        let Some(indent) = indent else {
            let inner = self.element(next, rest, value, None, &self.arrow, long);
            return format!("{key}{arrow}{open}{inner}{close}");
        };
        let inside = format!("{indent}{}", self.unit);
        let inner = self.element(next, rest, value, Some(&inside), &self.arrow, long);
        let comma = if self.trailing { "," } else { "" };
        let line = self.line;
        format!("{key}{arrow}{open}{line}{inside}{inner}{comma}{line}{indent}{close}")
    }

    /// What is between a new key and its value in `array`: aligned with the
    /// others, where they are.
    fn arrow(&self, text: &str, array: &Array, key: &str) -> String {
        let columns: Vec<(usize, &str)> = array
            .items
            .iter()
            .filter_map(|item| {
                let (before, after) = arrow(text, item)?;
                let key = text.get(item.at.start..item.key.as_ref()?.end)?;
                Some((key.chars().count() + before.chars().count(), after))
            })
            .collect();
        let keys = array.items.iter().filter_map(|item| item.key.clone());
        let widths: Vec<usize> = keys.map(|key| key.len()).collect();
        let aligned = match columns.as_slice() {
            [(column, after), rest @ ..]
                if !rest.is_empty()
                    && rest.iter().all(|(other, _)| other == column)
                    && widths.iter().any(|width| Some(width) != widths.first()) =>
            {
                Some((*column, *after))
            }
            _ => None,
        };
        match aligned {
            Some((column, after)) => {
                let space = column.saturating_sub(key.chars().count()).max(1);
                format!("{}=>{after}", " ".repeat(space))
            }
            None => self.arrow.clone(),
        }
    }
}

/// Puts an element for `path` that holds `value` in `array`: in its order,
/// where its keys are sorted, and last where they are not.
pub(super) fn insert(
    text: &str,
    array: &Array,
    path: &[String],
    value: &str,
    style: &Style,
) -> Edits {
    let mut edits = Edits::default();
    let items = &array.items;
    let (name, rest) = path
        .split_first()
        .map_or(("", &[][..]), |(name, rest)| (name.as_str(), rest));
    let sorted = items.len() > 1
        && items.is_sorted_by_key(|item| item.name.as_deref())
        && items.iter().all(|item| item.name.is_some());
    let at = if sorted {
        items.partition_point(|item| item.name.as_deref() < Some(name))
    } else {
        items.len()
    };
    let key = style.quoting.quoted(name);
    let arrow = style.arrow(text, array, &key);
    let element =
        |indent: Option<&str>| style.element(name, rest, value, indent, &arrow, array.long);
    let line = style.line;
    let comma = if style.trailing { "," } else { "" };

    let Some(first) = items.first() else {
        let outer = indent(text, array.at.start);
        let inner = format!("{outer}{}", style.unit);
        let element = element(Some(&inner));
        let inside = text.get(array.open..array.close).unwrap_or_default();
        if inside.trim().is_empty() {
            edits.replace(
                array.open..array.close,
                format!("{line}{inner}{element}{comma}{line}{outer}"),
            );
        } else if let Some(start) = line_start(text, array.close) {
            edits.replace(start..start, format!("{inner}{element}{comma}{line}"));
        } else {
            edits.replace(
                array.close..array.close,
                format!("{line}{inner}{element}{comma}{line}{outer}"),
            );
        }
        return edits;
    };

    if line_start(text, first.at.start).is_some() {
        if let Some(next) = items.get(at) {
            if let Some(start) = first_line(text, array, at) {
                let indent = indent(text, next.at.start);
                edits.replace(
                    start..start,
                    format!("{indent}{},{line}", element(Some(indent))),
                );
                return edits;
            }
        } else {
            let last = items.last().unwrap_or(first);
            let comma = self::comma(text, last.at.end);
            let after = comma.map_or(last.at.end, |comma| comma + 1);
            if let Some(end) = line_end(text, after) {
                let indent = indent(text, last.at.start);
                let element = element(Some(indent));
                if comma.is_some() {
                    edits.replace(end..end, format!("{indent}{element},{line}"));
                } else {
                    edits.replace(last.at.end..last.at.end, ",");
                    edits.replace(end..end, format!("{indent}{element}{line}"));
                }
                return edits;
            }
        }
    }

    // On one line with the others.
    let between = items
        .get(1)
        .and_then(|second| text.get(first.at.end..second.at.start))
        .filter(|between| {
            between
                .trim_start_matches(',')
                .trim_matches([' ', '\t'])
                .is_empty()
                && between.starts_with(',')
        });
    let between = between.unwrap_or(", ");
    match at.checked_sub(1).and_then(|before| items.get(before)) {
        Some(before) => edits.replace(
            before.at.end..before.at.end,
            format!("{between}{}", element(None)),
        ),
        None => edits.replace(
            first.at.start..first.at.start,
            format!("{}{between}", element(None)),
        ),
    }
    edits
}

/// Takes the element at `at` out of `array`, with its comma, and with its
/// lines where it has them to itself.
pub(super) fn remove(text: &str, array: &Array, at: usize) -> Option<Edits> {
    let mut edits = Edits::default();
    let items = &array.items;
    let item = items.get(at)?;
    let comma = comma(text, item.at.end);
    let after = comma.map_or(item.at.end, |comma| comma + 1);
    let blank = |range: std::ops::Range<usize>| {
        text.get(range).is_some_and(|space| space.trim().is_empty())
    };
    if items.len() == 1 && blank(array.open..item.at.start) && blank(after..array.close) {
        edits.replace(array.open..array.close, "");
        return Some(edits);
    }
    let before = at.checked_sub(1).and_then(|before| items.get(before));
    if let (Some(start), Some(end)) = (first_line(text, array, at), line_end(text, after)) {
        edits.replace(start..end, "");
        // The comma of the one before was there for this one.
        if comma.is_none()
            && let Some(before) = before.and_then(|before| self::comma(text, before.at.end))
        {
            edits.replace(before..before + 1, "");
        }
        return Some(edits);
    }
    match (before, items.get(at + 1)) {
        (Some(before), _) => edits.replace(before.at.end..item.at.end, ""),
        (None, Some(next)) => edits.replace(item.at.start..next.at.start, ""),
        (None, None) => edits.replace(item.at.start..after, ""),
    }
    Some(edits)
}

/// The space before and after the `=>` of an element with a key, where only
/// space is around it.
fn arrow<'t>(text: &'t str, item: &Item) -> Option<(&'t str, &'t str)> {
    let between = text.get(item.key.as_ref()?.end..value(item).start)?;
    let (before, after) = between.split_once("=>")?;
    let space = |space: &str| {
        space
            .chars()
            .all(|character| character == ' ' || character == '\t')
    };
    (space(before) && space(after)).then_some((before, after))
}

/// Where the value of an element is.
fn value(item: &Item) -> std::ops::Range<usize> {
    match &item.value {
        Node::Text { at, .. } | Node::Kept { at, .. } => at.clone(),
        Node::Array(array) => array.at.clone(),
    }
}

/// The first byte after the space and comments at `from`.
fn skip(text: &str, from: usize) -> usize {
    let mut at = from;
    loop {
        let rest = text.get(at..).unwrap_or_default();
        let code = rest.trim_start();
        at += rest.len() - code.len();
        if code.starts_with("//") || (code.starts_with('#') && !code.starts_with("#[")) {
            at += code.find('\n').unwrap_or(code.len());
        } else if let Some(comment) = code.strip_prefix("/*") {
            at += comment.find("*/").map_or(code.len(), |end| end + 4);
        } else {
            return at;
        }
    }
}

/// Where the comma after what ends at `end` is, if one is next.
fn comma(text: &str, end: usize) -> Option<usize> {
    let at = skip(text, end);
    text.get(at..)?.starts_with(',').then_some(at)
}

/// The start of the line `at` is on, where only space is before it there.
fn line_start(text: &str, at: usize) -> Option<usize> {
    let before = text.get(..at)?;
    let line = before.trim_end_matches([' ', '\t']);
    (line.is_empty() || line.ends_with('\n')).then_some(line.len())
}

/// The byte after the line `at` is on, where only space and comments are
/// after it there.
fn line_end(text: &str, at: usize) -> Option<usize> {
    let mut at = at;
    loop {
        let rest = text.get(at..)?;
        let code = rest.trim_start_matches([' ', '\t']);
        at += rest.len() - code.len();
        if code.starts_with("//") || code.starts_with('#') {
            at += code.find('\n')?;
        } else if let Some(comment) = code.strip_prefix("/*") {
            let end = comment.find("*/")?;
            if comment.get(..end)?.contains('\n') {
                return None;
            }
            at += end + 4;
        } else {
            let end = ["\r\n", "\n"]
                .into_iter()
                .find(|end| code.starts_with(end))?;
            return Some(at + end.len());
        }
    }
}

/// The start of the lines of the element at `at`, with a doc comment right
/// above it, where it has its lines to itself.
fn first_line(text: &str, array: &Array, at: usize) -> Option<usize> {
    let item = array.items.get(at)?;
    let start = line_start(text, item.at.start)?;
    let limit = at
        .checked_sub(1)
        .and_then(|before| array.items.get(before))
        .map_or(array.open, |before| before.at.end);
    let above = text.get(limit..start)?;
    let above = above.strip_suffix('\n').unwrap_or(above);
    let above = above
        .strip_suffix('\r')
        .unwrap_or(above)
        .trim_end_matches([' ', '\t']);
    let doc = above.rfind("/**").filter(|doc| {
        above.ends_with("*/")
            && above
                .get(doc + 2..)
                .is_some_and(|inside| inside.matches("*/").count() == 1)
    });
    let doc = doc.and_then(|doc| line_start(text, limit + doc));
    Some(doc.unwrap_or(start))
}

/// The space at the start of the line `at` is on.
fn indent(text: &str, at: usize) -> &str {
    let before = text.get(..at).unwrap_or_default();
    let line = before
        .rfind('\n')
        .map_or(before, |end| before.get(end + 1..).unwrap_or_default());
    let code = line.trim_start_matches([' ', '\t']);
    line.get(..line.len() - code.len()).unwrap_or_default()
}
