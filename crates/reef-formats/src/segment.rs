//! A run of text in a document that is one message: its words, the parts that
//! are kept as they are, and how its lines are laid out.
//!
//! What is kept, such as inline code, a link's address or a template's
//! `{{ name }}`, is in the message as `{1}`, `{2}`, … in the order it is
//! written. It is never sent to be translated, and a write puts it back from
//! the file as it is there.

use std::ops::Range;

/// One part of a segment, as the file has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Part {
    /// Text to translate, as the message says it.
    Text(String),
    /// What is written as it is, never translated: `{n}` in the message.
    Kept(String),
    /// A line's end within the text, which a reader reads as a space: a space
    /// in the message.
    Soft,
    /// A line's end the text keeps: `\n` in the message.
    Hard,
}

/// The parts of a text, with what is in the form of a placeholder kept as it
/// is, so that `{1}` written in a document is never read as one.
pub(crate) fn text(parts: &mut Vec<Part>, text: &str) {
    let mut rest = text;
    while let Some((before, kept, after)) = placeholder(rest) {
        push(parts, before);
        parts.push(Part::Kept(kept.to_owned()));
        rest = after;
    }
    push(parts, rest);
}

fn push(parts: &mut Vec<Part>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(Part::Text(last)) = parts.last_mut() {
        last.push_str(text);
    } else {
        parts.push(Part::Text(text.to_owned()));
    }
}

/// The first `{digits}` in `text`, with what is before and after it.
fn placeholder(text: &str) -> Option<(&str, &str, &str)> {
    let mut from = 0;
    while let Some(open) = text.get(from..)?.find('{') {
        let at = from + open;
        let digits = text.get(at + 1..)?;
        let length = digits.find(|char: char| !char.is_ascii_digit())?;
        if length > 0 && digits.get(length..)?.starts_with('}') {
            let end = at + length + 2;
            return Some((text.get(..at)?, text.get(at..end)?, text.get(end..)?));
        }
        from = at + 1;
    }
    None
}

/// How a segment's lines are laid out, so that a new text is laid out alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lines {
    /// The column its first line starts at, in characters.
    pub(crate) first: usize,
    /// What starts each line after the first: the indentation, and in
    /// Markdown the `>` of a quote.
    pub(crate) prefix: String,
    /// What ends a line before its end at a line's end the text keeps: `\` or
    /// two spaces in Markdown, and nothing elsewhere.
    pub(crate) hard: String,
    /// The file's line end.
    pub(crate) newline: &'static str,
    /// Where lines end.
    pub(crate) wrap: Wrap,
}

/// Where the lines of a segment end, other than where its text says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wrap {
    /// It is on one line.
    Never,
    /// Each sentence starts a line.
    Sentences,
    /// No line is longer than this many characters where a word can wait for
    /// the next.
    Width(usize),
}

impl Lines {
    /// How the segment at `range` of `text` is laid out. `prefix` says how
    /// long the prefix of a line is, and `hard` how a line the text keeps ends.
    pub(crate) fn of(
        text: &str,
        range: &Range<usize>,
        parts: &[Part],
        prefix: &dyn Fn(&str) -> usize,
        hard: &str,
    ) -> Self {
        let start = text
            .get(..range.start)
            .and_then(|before| before.rfind('\n'))
            .map_or(0, |end| end + 1);
        let inside = text.get(start..range.end).unwrap_or_default();
        let mut lines = inside.split('\n');
        let first_line = lines.next().unwrap_or_default();
        let first = width(text.get(start..range.start).unwrap_or_default());
        let second = lines.next().map(|line| {
            let line = line.trim_end_matches('\r');
            line.get(..prefix(line)).unwrap_or_default().to_owned()
        });
        let widest = inside
            .split('\n')
            .map(|line| width(line.trim_end_matches('\r')))
            .max()
            .unwrap_or_default();
        let derived = || {
            first_line
                .get(..range.start - start)
                .unwrap_or_default()
                .chars()
                .map(|char| {
                    if char == '>' || char.is_whitespace() {
                        char
                    } else {
                        ' '
                    }
                })
                .collect()
        };
        Self {
            first,
            prefix: second.unwrap_or_else(derived),
            hard: hard.to_owned(),
            newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
            wrap: wrap(parts, widest),
        }
    }
}

/// How lines end: with sentences where every line the text runs over ends
/// one, and at the widest line where not.
fn wrap(parts: &[Part], widest: usize) -> Wrap {
    let mut soft = parts
        .iter()
        .enumerate()
        .filter(|(_, part)| **part == Part::Soft)
        .peekable();
    if soft.peek().is_none() {
        return Wrap::Never;
    }
    let sentence = |at: usize| {
        let before = at.checked_sub(1).and_then(|before| parts.get(before));
        matches!(before, Some(Part::Text(text)) if ends_sentence(text))
    };
    if soft.all(|(at, _)| sentence(at)) {
        Wrap::Sentences
    } else {
        Wrap::Width(widest)
    }
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end().ends_with(['.', '!', '?'])
}

fn width(text: &str) -> usize {
    text.chars().count()
}

/// A segment as it is read: its message, and what a write needs to write
/// another in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Segment {
    /// Its key, in the document.
    pub(crate) key: String,
    /// The bytes it is written in.
    pub(crate) range: Range<usize>,
    /// Its message.
    pub(crate) message: String,
    /// How another text is written in its place.
    pub(crate) form: Form,
}

/// How a segment's text is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Form {
    /// Prose, with parts kept and lines laid out.
    Prose {
        /// What each placeholder stands for, the first first.
        kept: Vec<String>,
        /// How its lines are laid out.
        lines: Lines,
    },
    /// A value in front matter, written as the value was.
    Value(crate::front::Quoting),
    /// An attribute's value in XML, between this quote.
    Attribute(lunarlight_xml::Quote),
}

impl Segment {
    /// The segment of prose at `range` of `text`, made of `parts`.
    pub(crate) fn prose(key: String, range: Range<usize>, parts: &[Part], lines: Lines) -> Self {
        let mut message = String::new();
        let mut kept = Vec::new();
        for part in parts {
            match part {
                Part::Text(text) => message.push_str(text),
                Part::Kept(raw) => {
                    kept.push(raw.clone());
                    message.push('{');
                    message.push_str(&kept.len().to_string());
                    message.push('}');
                }
                Part::Soft => message.push(' '),
                Part::Hard => message.push('\n'),
            }
        }
        Self {
            key,
            range,
            message,
            form: Form::Prose { kept, lines },
        }
    }

    /// Whether it has anything to translate: a letter outside its
    /// placeholders.
    pub(crate) fn has_words(&self) -> bool {
        let mut rest = self.message.as_str();
        while let Some((before, _, after)) = placeholder(rest) {
            if before.contains(char::is_alphabetic) {
                return true;
            }
            rest = after;
        }
        rest.contains(char::is_alphabetic)
    }
}

/// One piece of a message to write.
enum Piece<'m> {
    /// Text, as the message says it and as the document writes it.
    Text(&'m str, String),
    Spaces(&'m str),
    Kept(&'m str),
    Hard,
}

/// The texts that may be written in place of a prose segment, the one most
/// like the file first: laid out as its lines are, and then on one line.
///
/// `escape` writes text as the document writes it, and `starts` says whether
/// a word may start a line.
///
/// # Errors
///
/// What the message names that the segment does not have, or why the document
/// cannot hold its text.
pub(crate) fn written(
    message: &str,
    kept: &[String],
    lines: &Lines,
    escape: Escape<'_>,
    starts: &dyn Fn(&str) -> bool,
) -> Result<Vec<String>, String> {
    let pieces = pieces(message, kept, escape)?;
    let mut texts = vec![layout(&pieces, lines, lines.wrap, starts)];
    if lines.wrap != Wrap::Never {
        texts.push(layout(&pieces, lines, Wrap::Never, starts));
    }
    Ok(texts)
}

/// Writes text as a document does, or says why it cannot.
type Escape<'e> = &'e dyn Fn(&str) -> Result<String, String>;

fn pieces<'m>(
    message: &'m str,
    kept: &'m [String],
    escape: Escape<'_>,
) -> Result<Vec<Piece<'m>>, String> {
    let mut pieces = Vec::new();
    let mut rest = message;
    while let Some((before, named, after)) = placeholder(rest) {
        words(before, escape, &mut pieces)?;
        let number: usize = named.trim_matches(['{', '}']).parse().unwrap_or_default();
        let raw = number
            .checked_sub(1)
            .and_then(|index| kept.get(index))
            .ok_or_else(|| format!("it names {named}, which the text does not have"))?;
        pieces.push(Piece::Kept(raw));
        rest = after;
    }
    words(rest, escape, &mut pieces)?;
    Ok(pieces)
}

/// The words of `text`, with the spaces and the line ends between them.
fn words<'m>(text: &'m str, escape: Escape<'_>, pieces: &mut Vec<Piece<'m>>) -> Result<(), String> {
    let word = |text: &'m str| escape(text).map(|written| Piece::Text(text, written));
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            pieces.push(Piece::Hard);
        }
        let mut from = 0;
        for (start, run) in runs(line) {
            if start > from {
                pieces.push(word(line.get(from..start).unwrap_or_default())?);
            }
            pieces.push(Piece::Spaces(run));
            from = start + run.len();
        }
        if from < line.len() {
            pieces.push(word(line.get(from..).unwrap_or_default())?);
        }
    }
    Ok(())
}

/// Each run of spaces in `line`, with where it starts.
fn runs(line: &str) -> Vec<(usize, &str)> {
    let mut runs = Vec::new();
    let mut start = None;
    for (at, char) in line.char_indices().chain([(line.len(), 'x')]) {
        match (char == ' ', start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                runs.push((from, line.get(from..at).unwrap_or_default()));
                start = None;
            }
            _ => {}
        }
    }
    runs
}

fn layout(
    pieces: &[Piece<'_>],
    lines: &Lines,
    wrap: Wrap,
    starts: &dyn Fn(&str) -> bool,
) -> String {
    let mut written = String::new();
    let mut column = lines.first;
    let indent = width(&lines.prefix);
    let mut previous = "";
    let mut at = 0;
    while let Some(piece) = pieces.get(at) {
        match piece {
            Piece::Spaces(run) => {
                // The word that follows, up to the next space or line.
                let word: String = pieces
                    .get(at + 1..)
                    .unwrap_or_default()
                    .iter()
                    .map_while(|piece| match piece {
                        Piece::Text(_, written) => Some(written.as_str()),
                        Piece::Kept(raw) => Some(*raw),
                        Piece::Spaces(_) | Piece::Hard => None,
                    })
                    .collect();
                let long = width(last_line(&word));
                let breaks = !word.is_empty()
                    && column > indent
                    && starts(&word)
                    && match wrap {
                        Wrap::Never => false,
                        Wrap::Sentences => ends_sentence(previous),
                        Wrap::Width(widest) => column + run.len() + long > widest,
                    };
                if breaks {
                    written.push_str(lines.newline);
                    written.push_str(&lines.prefix);
                    column = indent;
                } else {
                    written.push_str(run);
                    column += run.len();
                }
            }
            Piece::Text(text, escaped) => {
                column += width(escaped);
                written.push_str(escaped);
                previous = text;
            }
            Piece::Kept(raw) => {
                written.push_str(raw);
                column = if raw.contains('\n') {
                    width(last_line(raw))
                } else {
                    column + width(raw)
                };
                previous = "";
            }
            Piece::Hard => {
                written.push_str(&lines.hard);
                written.push_str(lines.newline);
                written.push_str(&lines.prefix);
                column = indent;
            }
        }
        at += 1;
    }
    written
}

fn last_line(text: &str) -> &str {
    text.rsplit('\n').next().unwrap_or(text)
}
