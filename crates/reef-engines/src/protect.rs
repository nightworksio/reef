//! Keeping placeholders, tags and message syntax away from a translation API.
//!
//! A text is cut into what is translated and what is kept: each placeholder
//! and tag, and in ICU or `MessageFormat` 2 everything but the text of its
//! patterns. What is kept is sent as an element the API leaves alone, with
//! its number, and put back by that number when the translation returns. An
//! element that does not come back leaves the placeholder missing, which the
//! checks then find: nothing is guessed.
//!
//! - [`Markup::Xml`], for `DeepL`: `<x id="0">:name</x>`, sent with
//!   `tag_handling = xml` and `ignore_tags = ["x"]`.
//! - [`Markup::Html`], for Google, Azure and `LibreTranslate`:
//!   `<span translate="no" class="notranslate" id="0">:name</span>`, sent as
//!   HTML. Google and `LibreTranslate` keep what says `translate="no"`, Azure
//!   what has the class `notranslate`.

use std::fmt::Write;
use std::ops::Range;

use lunarlight_messageformat as mf;
use lunarlight_xml::{Escape, Unwritable};
use reef_memory::{Abstracted, SlotKind};
use reef_model::Syntax;

/// How what is kept is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Markup {
    /// As XML elements the API ignores.
    Xml,
    /// As HTML elements that say they are not to be translated.
    Html,
}

/// A text, cut into what is translated and what is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Protected {
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Text(String),
    Kept(String),
}

impl Protected {
    /// `text`, written in `syntax`, cut apart.
    pub(crate) fn of(text: &str, syntax: Syntax) -> Self {
        let mut kept: Vec<Range<usize>> = syntax_of(text, syntax);
        let read = Abstracted::of(text, syntax);
        let slots = read.slots().iter();
        kept.extend(
            slots
                .filter(|slot| slot.kind != SlotKind::Number)
                .map(|slot| slot.range.clone()),
        );
        kept.sort_by_key(|range| (range.start, range.end));
        let mut pieces = Vec::new();
        let mut at = 0;
        for range in kept {
            if range.start > at {
                pieces.push(Piece::Text(slice(text, at..range.start)));
            }
            let start = range.start.max(at);
            if range.end > start {
                match pieces.last_mut() {
                    Some(Piece::Kept(before)) if start == at => {
                        before.push_str(&slice(text, start..range.end));
                    }
                    _ => pieces.push(Piece::Kept(slice(text, start..range.end))),
                }
                at = range.end;
            }
        }
        if at < text.len() {
            pieces.push(Piece::Text(slice(text, at..text.len())));
        }
        Self { pieces }
    }

    /// The text as it is sent, marked as `markup` says.
    ///
    /// # Errors
    ///
    /// The first character neither XML nor HTML can hold, such as a control
    /// character.
    pub(crate) fn marked(&self, markup: Markup) -> Result<String, Unwritable> {
        let escape = Escape::new().greater(true);
        let mut out = String::new();
        let mut kept = 0;
        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => out.push_str(&escape.text(text)?),
                Piece::Kept(text) => {
                    let text = escape.text(text)?;
                    let _ = match markup {
                        Markup::Xml => write!(out, "<x id=\"{kept}\">{text}</x>"),
                        Markup::Html => write!(
                            out,
                            "<span translate=\"no\" class=\"notranslate\" id=\"{kept}\">{text}</span>"
                        ),
                    };
                    kept += 1;
                }
            }
        }
        Ok(out)
    }

    /// `translated`, which the API answered for [`marked`](Self::marked), with
    /// what was kept put back by its number, and the rest unescaped.
    pub(crate) fn restored(&self, translated: &str) -> String {
        let kept: Vec<&str> = self
            .pieces
            .iter()
            .filter_map(|piece| match piece {
                Piece::Kept(text) => Some(text.as_str()),
                Piece::Text(_) => None,
            })
            .collect();
        let mut out = String::new();
        let mut rest = translated;
        while let Some(open) = rest.find('<') {
            let (before, from) = rest.split_at(open);
            out.push_str(&unescaped(before));
            if let Some((text, after)) =
                element(from).and_then(|(id, after)| Some((*kept.get(id)?, after)))
            {
                out.push_str(text);
                rest = after;
            } else {
                out.push('<');
                rest = from.get(1..).unwrap_or_default();
            }
        }
        out.push_str(&unescaped(rest));
        out
    }
}

/// The bytes of `text` that are its syntax and not its text, where it reads
/// as ICU or `MessageFormat` 2.
fn syntax_of(text: &str, syntax: Syntax) -> Vec<Range<usize>> {
    let syntax = match syntax {
        Syntax::Plain => return Vec::new(),
        Syntax::Icu => mf::Syntax::One,
        Syntax::Mf2 => mf::Syntax::Two,
    };
    let Ok(message) = mf::Message::parse(text, syntax) else {
        return Vec::new();
    };
    let mut texts: Vec<Range<usize>> = Vec::new();
    spans(message.pattern(), &mut texts);
    texts.sort_by_key(|range| range.start);
    let mut kept = Vec::new();
    let mut at = 0;
    for range in texts {
        if range.start > at {
            kept.push(at..range.start);
        }
        at = at.max(range.end);
    }
    if at < text.len() {
        kept.push(at..text.len());
    }
    kept
}

/// The spans of the text in `pattern`, and in the patterns it chooses
/// between.
fn spans(pattern: &[mf::Part], texts: &mut Vec<Range<usize>>) {
    for part in pattern {
        match part {
            mf::Part::Text(text) => texts.push(text.span.clone()),
            mf::Part::Select(select) => {
                for variant in &select.variants {
                    spans(&variant.pattern, texts);
                }
            }
            mf::Part::Expression(_) | mf::Part::Markup(_) => {}
        }
    }
}

fn slice(text: &str, range: Range<usize>) -> String {
    text.get(range).unwrap_or_default().to_owned()
}

/// An element that keeps something, at the start of `text`: its number, and
/// what follows its end.
fn element(text: &str) -> Option<(usize, &str)> {
    let end = text.find('>')?;
    let (open, after) = text.split_at(end + 1);
    let name: String = open
        .trim_start_matches('<')
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect();
    if name.is_empty() {
        return None;
    }
    let id = open.split_once("id=")?.1;
    let id: String = id
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let id = id.parse().ok()?;
    if open.ends_with("/>") {
        return Some((id, after));
    }
    let close = format!("</{name}>");
    let at = after.find(&close)?;
    Some((id, after.get(at + close.len()..).unwrap_or_default()))
}

/// `text`, with the entities a translation API writes read back.
fn unescaped(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let entity = from.find(';').and_then(|end| {
            let name = from.get(1..end)?;
            let character = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((character, from.get(end + 1..).unwrap_or_default()))
        });
        if let Some((character, after)) = entity {
            out.push(character);
            rest = after;
        } else {
            out.push('&');
            rest = from.get(1..).unwrap_or_default();
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests;
