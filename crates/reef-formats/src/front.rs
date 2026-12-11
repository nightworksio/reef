//! The fields of a document's front matter that are translated.
//!
//! Front matter is YAML between `---` lines or TOML between `+++` lines. A
//! field is named by the keys that lead to it, with a dot between them:
//! `title`, or `seo.title` for `title` in the table `seo`. Only text is read:
//! a list, a table or a field the catalog does not name is kept as it is.
//!
//! `lunarlight-markdown` says where the front matter is, and could set a field
//! in it. Reef writes its own, for what that does not keep: a folded block
//! (`>`) stays one, and a word YAML 1.1 reads as a boolean, such as `no`, is
//! quoted, as readers of sites' front matter still follow it.

use std::fmt::Write;
use std::ops::Range;

use saphyr_parser::{Event, Parser, ScalarStyle};
use toml::de::{DeTable, DeValue};

use crate::Error;
use crate::segment::{Form, Segment};

/// What front matter is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Matter {
    /// YAML, between `---` lines.
    Yaml,
    /// TOML, between `+++` lines.
    Toml,
}

/// How a value is written, so that a new one is written the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Quoting {
    /// YAML without quotes.
    Plain,
    /// YAML between `'`.
    Single,
    /// YAML between `"`.
    Double,
    /// A YAML block, `|` or `>`, with the line that starts it, the
    /// indentation of its lines and the line end after it.
    Block {
        /// `|`, `>-` or the like.
        head: String,
        /// What each of its lines starts with.
        indent: String,
        /// The line end after its last line, if there is one.
        end: String,
        /// The line end between its lines.
        newline: &'static str,
    },
    /// TOML between `"`.
    Basic,
    /// TOML between `'`.
    Literal,
    /// TOML between `"""`, with the line end that may follow the first.
    MultiBasic(&'static str),
    /// TOML between `'''`, with the line end that may follow the first.
    MultiLiteral(&'static str),
}

/// The fields named in `wanted` of the front matter at `inner` of `text`.
///
/// # Errors
///
/// When the front matter is not in its language.
pub(crate) fn fields(
    text: &str,
    matter: Matter,
    inner: Range<usize>,
    wanted: &[String],
) -> Result<Vec<Segment>, Error> {
    let written = text.get(inner.clone()).unwrap_or_default();
    let mut found = match matter {
        Matter::Yaml => yaml(written, wanted).map_err(|(at, what)| {
            Error::at(
                text,
                inner.start + at,
                format!("the front matter is not YAML: {what}"),
            )
        })?,
        Matter::Toml => toml(written, wanted).map_err(|(at, what)| {
            Error::at(
                text,
                inner.start + at,
                format!("the front matter is not TOML: {what}"),
            )
        })?,
    };
    found.sort_by_key(|(name, ..)| wanted.iter().position(|wanted| wanted == name));
    // A field written twice would be two messages of one name.
    if let Some((_, (name, _, range, _))) = found
        .iter()
        .zip(found.iter().skip(1))
        .find(|(first, second)| first.0 == second.0)
    {
        return Err(Error::at(
            text,
            inner.start + range.start,
            format!("the front matter has `{name}` twice"),
        ));
    }
    Ok(found
        .into_iter()
        .map(|(key, value, range, quoting)| Segment {
            key,
            range: inner.start + range.start..inner.start + range.end,
            message: value,
            form: Form::Value(quoting),
        })
        .collect())
}

/// A field: its name, its value, where its value is written and how.
type Field = (String, String, Range<usize>, Quoting);

/// The one of `wanted` that the keys of `path` lead to, with a dot between
/// them. It stops at the first key that leads to none, so that front matter
/// many tables deep is not joined for each of its values.
fn field<'p>(
    path: &(impl Iterator<Item = Option<&'p str>> + Clone),
    wanted: &[String],
) -> Option<String> {
    let leads = |field: &&String| {
        let mut path = path.clone();
        let first = path.next().flatten();
        let mut rest = first.and_then(|key| field.strip_prefix(key));
        for key in path {
            rest = rest.and_then(|rest| rest.strip_prefix('.')?.strip_prefix(key?));
            if rest.is_none() {
                break;
            }
        }
        rest == Some("")
    };
    wanted.iter().find(leads).cloned()
}

/// The text fields of YAML that are in `wanted`, by the keys of the mappings
/// that lead to them.
fn yaml(written: &str, wanted: &[String]) -> Result<Vec<Field>, (usize, String)> {
    // The parser counts characters, and the text is cut in bytes.
    let bytes: Vec<usize> = written
        .char_indices()
        .map(|(at, _)| at)
        .chain([written.len()])
        .collect();
    let byte = |index: usize| bytes.get(index).copied().unwrap_or(written.len());
    // Where each value on the way to the one being read is.
    let mut frames: Vec<Frame> = Vec::new();
    let mut fields = Vec::new();
    for event in Parser::new_from_str(written) {
        let (event, span) =
            event.map_err(|error| (byte(error.marker().index()), error.info().to_owned()))?;
        let range = byte(span.start.index())..byte(span.end.index());
        match event {
            Event::MappingStart(..) => frames.push(Frame::Mapping(None)),
            Event::SequenceStart(..) => frames.push(Frame::Sequence),
            Event::MappingEnd | Event::SequenceEnd => {
                frames.pop();
                done(&mut frames);
            }
            Event::Scalar(value, style, ..) => match frames.last_mut() {
                Some(Frame::Mapping(key @ None)) => *key = Some(value.into_owned()),
                Some(Frame::Mapping(Some(_))) => {
                    let path = frames.iter().map(|frame| match frame {
                        Frame::Mapping(key) => key.as_deref(),
                        Frame::Sequence => None,
                    });
                    if let Some(name) = field(&path, wanted) {
                        let quoting = quoting(written, &range, style);
                        fields.push((name, value.into_owned(), range, quoting));
                    }
                    done(&mut frames);
                }
                _ => {}
            },
            Event::Alias(_) => match frames.last_mut() {
                Some(Frame::Mapping(key @ None)) => *key = Some(String::new()),
                _ => done(&mut frames),
            },
            _ => {}
        }
    }
    Ok(fields)
}

/// A mapping, with the key whose value is being read, or a sequence.
enum Frame {
    Mapping(Option<String>),
    Sequence,
}

/// The value of the innermost mapping's key has been read.
fn done(frames: &mut [Frame]) {
    if let Some(Frame::Mapping(key)) = frames.last_mut() {
        *key = None;
    }
}

fn quoting(written: &str, range: &Range<usize>, style: ScalarStyle) -> Quoting {
    match style {
        ScalarStyle::Plain => Quoting::Plain,
        ScalarStyle::SingleQuoted => Quoting::Single,
        ScalarStyle::DoubleQuoted => Quoting::Double,
        ScalarStyle::Literal | ScalarStyle::Folded => {
            let block = written.get(range.clone()).unwrap_or_default();
            let (head, lines) = block.split_once('\n').unwrap_or((block, ""));
            let indent = lines
                .lines()
                .find(|line| !line.trim().is_empty())
                .and_then(|line| line.get(..line.len() - line.trim_start().len()))
                .unwrap_or("  ");
            let end = if block.ends_with("\r\n") {
                "\r\n"
            } else if block.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            Quoting::Block {
                head: head.trim_end_matches('\r').to_owned(),
                indent: indent.to_owned(),
                end: end.to_owned(),
                newline: if block.contains("\r\n") { "\r\n" } else { "\n" },
            }
        }
    }
}

/// The text fields of TOML that are in `wanted`, by the keys of the tables
/// that lead to them.
fn toml(written: &str, wanted: &[String]) -> Result<Vec<Field>, (usize, String)> {
    let table = DeTable::parse(written).map_err(|error| {
        let at = error.span().map_or(0, |span| span.start);
        (at, error.message().to_owned())
    })?;
    let mut fields = Vec::new();
    strings(
        written,
        table.get_ref(),
        &mut Vec::new(),
        wanted,
        &mut fields,
    );
    Ok(fields)
}

fn strings<'t>(
    written: &str,
    table: &'t DeTable<'_>,
    path: &mut Vec<&'t str>,
    wanted: &[String],
    fields: &mut Vec<Field>,
) {
    for (key, value) in table {
        path.push(key.get_ref());
        match value.get_ref() {
            DeValue::String(text) => {
                let range = value.span();
                let raw = written.get(range.clone()).unwrap_or_default();
                let open = raw.get(3..).map_or("", |after| {
                    ["\r\n", "\n"]
                        .into_iter()
                        .find(|end| after.starts_with(end))
                        .unwrap_or_default()
                });
                let quoting = if raw.starts_with("\"\"\"") {
                    Quoting::MultiBasic(open)
                } else if raw.starts_with("'''") {
                    Quoting::MultiLiteral(open)
                } else if raw.starts_with('\'') {
                    Quoting::Literal
                } else {
                    Quoting::Basic
                };
                let name = field(&path.iter().copied().map(Some), wanted);
                fields.extend(name.map(|name| (name, text.to_string(), range, quoting)));
            }
            DeValue::Table(inner) => strings(written, inner, path, wanted, fields),
            _ => {}
        }
        path.pop();
    }
}

/// The texts `value` may be written as, the one most like the file first.
pub(crate) fn written(value: &str, quoting: &Quoting) -> Vec<String> {
    let line = !value.contains(['\n', '\r']);
    let mut texts = Vec::new();
    match quoting {
        Quoting::Plain if plain(value) => texts.push(value.to_owned()),
        Quoting::Single if line => texts.push(format!("'{}'", value.replace('\'', "''"))),
        Quoting::Block {
            head,
            indent,
            end,
            newline,
        } => {
            let lines: Vec<String> = value
                .trim_end_matches('\n')
                .split('\n')
                .map(|line| format!("{indent}{line}"))
                .collect();
            texts.push(format!("{head}{newline}{}{end}", lines.join(newline)));
            texts.push(format!("{}{end}", double(value, false)));
            return texts;
        }
        Quoting::Literal if line && !value.contains(['\'']) && !control(value) => {
            texts.push(format!("'{value}'"));
        }
        Quoting::MultiLiteral(open) if !value.contains("'''") && !control(value) => {
            texts.push(format!("'''{open}{value}'''"));
        }
        // `"""…"""`: the value escaped as between `"`, with its line ends as
        // they are.
        Quoting::MultiBasic(open) => {
            let quoted = double(value, true);
            let inner = quoted.get(1..quoted.len() - 1).unwrap_or_default();
            texts.push(format!("\"\"\"{open}{inner}\"\"\""));
        }
        _ => {}
    }
    texts.push(double(value, false));
    texts
}

/// `value` between `"`, escaped as YAML and TOML both read it. A line's end is
/// written as it is where `lines` says so.
fn double(value: &str, lines: bool) -> String {
    let mut written = String::from("\"");
    for char in value.chars() {
        match char {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            '\n' if lines => written.push('\n'),
            '\n' => written.push_str("\\n"),
            '\t' => written.push_str("\\t"),
            '\r' => written.push_str("\\r"),
            char if char.is_control() => {
                let _ = write!(written, "\\u{:04X}", u32::from(char));
            }
            char => written.push(char),
        }
    }
    written.push('"');
    written
}

fn control(value: &str) -> bool {
    value.contains(|char: char| char.is_control() && char != '\t')
}

/// Whether YAML reads `value` written without quotes as the same text.
fn plain(value: &str) -> bool {
    let first = value.chars().next();
    !value.is_empty()
        && value.trim() == value
        && !control(value)
        && !value.contains(": ")
        && !value.contains(" #")
        && !value.ends_with(':')
        && !first
            .is_some_and(|first| "-?:,[]{}#&*!|>'\"%@`".contains(first) || first.is_ascii_digit())
        && !matches!(
            value.to_lowercase().as_str(),
            "null"
                | "~"
                | "true"
                | "false"
                | "yes"
                | "no"
                | "on"
                | "off"
                | "y"
                | "n"
                | ".inf"
                | ".nan"
        )
}
