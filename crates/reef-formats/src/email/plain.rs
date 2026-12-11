//! A plain-text email template: its subject and preheader, and a message for
//! each paragraph.

use std::ops::Range;

use super::Template;
use crate::document::Document;
use crate::segment::{self, Part, Prefix, Segment};
use crate::{Error, File};

/// What says a template is HTML, which is not read as text.
const HTML: [&str; 3] = ["<!doctype", "<html", "<body"];

/// A plain-text template.
pub(crate) struct Plain;

impl Document for Plain {
    fn segments(&self, _: &File<'_>, text: &str) -> Result<Vec<Segment>, Error> {
        let lower = text.to_ascii_lowercase();
        if let Some(at) = HTML.iter().filter_map(|tag| lower.find(tag)).min() {
            return Err(Error::at(
                text,
                at,
                "this is an HTML template, and Reef reads MJML and plain text",
            ));
        }
        let mut segments = Vec::new();
        let mut lines = lines(text).peekable();
        // The headers, each on a line of its own at the start.
        while let Some((key, range)) = lines
            .peek()
            .and_then(|line| header(text, line))
            .filter(|(key, _)| segments.iter().all(|segment: &Segment| segment.key != *key))
        {
            lines.next();
            segments.push(prose(text, key.to_owned(), range));
        }
        // The paragraphs, between blank lines. The text ends one.
        let mut paragraph: Option<Range<usize>> = None;
        let mut number = 0;
        for line in lines.chain(std::iter::once(0..0)) {
            if !text.get(line.clone()).unwrap_or_default().trim().is_empty() {
                let start = paragraph.map_or(line.start, |paragraph| paragraph.start);
                paragraph = Some(start..line.end);
            } else if let Some(range) = paragraph.take() {
                number += 1;
                segments.push(prose(text, number.to_string(), range));
            }
        }
        Ok(segments)
    }
}

/// Each line of `text`, without its line end.
fn lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    text.split_inclusive('\n').scan(0, |start, line| {
        let range = *start..*start + line.trim_end_matches(['\n', '\r']).len();
        *start += line.len();
        Some(range)
    })
}

/// The header a line is, and where its value is.
fn header(text: &str, line: &Range<usize>) -> Option<(&'static str, Range<usize>)> {
    let written = text.get(line.clone())?;
    let (name, value) = written.split_once(':')?;
    let key = ["subject", "preheader"]
        .into_iter()
        .find(|key| name.eq_ignore_ascii_case(key))?;
    let start = line.end - value.trim_start().len();
    Some((key, start..line.end))
}

/// The paragraph at `range`, its leading and trailing spaces left out.
fn prose(text: &str, key: String, range: Range<usize>) -> Segment {
    let written = text.get(range.clone()).unwrap_or_default();
    let start = range.start + (written.len() - written.trim_start().len());
    let range = start..range.start + written.trim_end().len();
    let mut parts = Vec::new();
    let mut lines = text.get(range.clone()).unwrap_or_default().split('\n');
    if let Some(first) = lines.next() {
        line(&mut parts, first);
    }
    // What indents every line after the first starts each, and what indents
    // one more is its own.
    let rest: Vec<&str> = lines.collect();
    let indent = rest
        .iter()
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or_default();
    for next in rest {
        parts.push(Part::Hard);
        line(&mut parts, next.get(indent..).unwrap_or_default());
    }
    Segment::prose(key, range, &parts, Prefix::Bytes(indent), "".into())
}

/// The parts of one line: what a template fills in and addresses kept, and
/// the rest as it is.
fn line(parts: &mut Vec<Part>, line: &str) {
    let line = line.trim_end_matches(['\r', ' ', '\t']);
    let template = Template::new(line);
    let mut from = 0;
    let mut at = 0;
    let mut before = None;
    while let Some(rest) = line.get(at..).filter(|rest| !rest.is_empty()) {
        let found = template
            .at(at, before)
            .or_else(|| address(&template, at, before));
        if let Some(length) = found {
            segment::text(parts, line.get(from..at).unwrap_or_default());
            parts.push(Part::Kept(
                rest.get(..length).unwrap_or_default().to_owned(),
            ));
            at += length;
            from = at;
            before = None;
            continue;
        }
        let char = rest.chars().next().unwrap_or(' ');
        before = Some(char);
        at += char.len_utf8();
    }
    segment::text(parts, line.get(from..).unwrap_or_default());
}

/// How long the web address at the byte `at` is, without the punctuation that
/// ends a sentence after it.
fn address(template: &Template<'_>, at: usize, before: Option<char>) -> Option<usize> {
    let rest = template.text.get(at..)?;
    if before.is_some_and(char::is_alphanumeric)
        || !(rest.starts_with("https://") || rest.starts_with("http://"))
    {
        return None;
    }
    // Up to a space, a quote or a bracket, or what a template fills in.
    let end = rest
        .char_indices()
        .find(|(after, char)| {
            char.is_whitespace()
                || "<>\"'".contains(*char)
                || template.at(at + after, None).is_some()
        })
        .map_or(rest.len(), |(at, _)| at);
    let address = rest
        .get(..end)?
        .trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
    Some(address.len())
}
