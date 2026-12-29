//! A text of the test language: `lunarlight-messageformat`'s
//! [`Pseudo`], for the syntaxes it does not know.
//!
//! It writes ICU, `MessageFormat` 2 and Laravel, and keeps what each of those
//! gives a meaning. A text of a syntax it does not know it writes around what
//! is to stay: each placeholder and tag, and, as in every text, a link, an
//! address and an HTML entity. Those three are taken out of a text it does
//! know first, with one character of the private use area in the place of
//! each, which it writes as it is, and are put back byte for byte.
//!
//! The placeholders of a plain text are read again: one that would no longer
//! have those of its source is not written.

use std::ops::Range;

use lunarlight_messageformat::laravel::Choice;
use lunarlight_messageformat::placeholder::{Style, lenient};
use lunarlight_messageformat::{Message, Pseudo, PseudoError, Syntax as Mf};
use lunarlight_prose::{Kind, Thresholds, kind};
use reef_model::{FormatId, Syntax};

/// `text`, of a catalog of `format` in `syntax`, as `pseudo` writes it. One
/// that is a link, a path, a number or a pattern alone, such as `d-m-Y`, says
/// nothing to a reader and is as it was.
///
/// # Errors
///
/// Why it cannot be written: it does not read, it would be too long, or its
/// placeholders would no longer be those of its source.
pub fn pseudo(
    text: &str,
    syntax: Syntax,
    format: FormatId,
    pseudo: &Pseudo,
) -> Result<String, String> {
    if is_value(text) {
        return Ok(text.to_owned());
    }
    let style = reef_formats::placeholders::style(format, syntax);
    let mut whole = links(text);
    whole.extend(entities(text));
    let laravel = style == Some(Style::Laravel);
    if syntax == Syntax::Plain {
        let found = placeholders(text, style).into_iter();
        // Laravel's own `:name` it knows, and what a bracket beside one does.
        let own = |range: &Range<usize>| laravel && text.get(range.start..).is_some_and(is_named);
        whole.extend(found.filter(|range| !own(range)));
    }
    let whole = merged(whole);
    // One linked message of vue-i18n's alone is marked where it is kept.
    if is_linked(text) && whole.first() == Some(&(0..text.len())) {
        return Ok(text.to_owned());
    }
    let said = |error: PseudoError| error.to_string();
    let written = if syntax == Syntax::Plain && !laravel {
        let written = pseudo.keeping(text, &whole).map_err(said)?;
        apart(written, text, whole.last())
    } else {
        let taken = Taken::of(text, whole)?;
        let written = match syntax {
            Syntax::Icu => pseudo.write(&taken.text, Mf::One),
            Syntax::Mf2 => pseudo.write(&taken.text, Mf::Two),
            Syntax::Plain => pseudo.laravel(&taken.text),
        };
        taken.restored(&written.map_err(said)?)
    };
    if syntax == Syntax::Plain && values(text, style) != values(&written, style) {
        return Err("its placeholders would not be those of its source".to_owned());
    }
    Ok(written)
}

/// `text`, of a catalog of `format` in `syntax`, with `name` around it in
/// characters nothing shows, so that a page it is on tells which it is. One of
/// several texts it says at once, as Laravel's, is marked by itself, and a
/// value the app reads is as it was.
///
/// # Errors
///
/// Why it cannot be marked: it does not read, or its placeholders would no
/// longer be those it has.
pub fn marked(text: &str, syntax: Syntax, format: FormatId, name: &str) -> Result<String, String> {
    if is_value(text) {
        return Ok(text.to_owned());
    }
    let style = reef_formats::placeholders::style(format, syntax);
    let said_in = |syntax| {
        let said = Message::said_in(text, syntax);
        said.map_err(|errors| {
            let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
            errors.join("; ")
        })
    };
    let mut parts = match syntax {
        Syntax::Icu => said_in(Mf::One)?,
        Syntax::Mf2 => said_in(Mf::Two)?,
        Syntax::Plain if style == Some(Style::Laravel) => {
            let choice = Choice::parse(text);
            let segments = choice.segments().iter();
            segments.map(|segment| segment.text.clone()).collect()
        }
        Syntax::Plain => {
            // vue-i18n would read what follows a link as part of its key.
            let last = merged(placeholders(text, style)).pop();
            let link = last.filter(|range| {
                range.end == text.len() && text.get(range.clone()).is_some_and(is_linked)
            });
            let end = link.map_or(text.len(), |link| link.start);
            vec![Range { start: 0, end }]
        }
    };
    parts.retain(|part| {
        text.get(part.clone())
            .is_some_and(|said| !said.trim().is_empty())
    });
    let marked = lunarlight_textmark::mark_each(text, name, &parts);
    let marked = marked.map_err(|error| error.to_string())?;
    let same = syntax != Syntax::Plain || values(text, style) == values(&marked, style);
    let kept = same.then_some(marked);
    kept.ok_or("its placeholders would not be those it has")
        .map_err(str::to_owned)
}

/// Whether `text` is a value the app reads, and no text for a person. A number
/// with a word, `1 week`, is one for a person, and so is what follows a price,
/// `/mo`, which reads as a path.
fn is_value(text: &str) -> bool {
    match kind(text, &Thresholds::default()) {
        Kind::Blank | Kind::Url | Kind::Email | Kind::Pattern(_) | Kind::Mime | Kind::Regex => true,
        Kind::Number => !text.contains(char::is_alphabetic),
        Kind::Path => text.trim_start_matches('/').contains(['/', '.', '\\']),
        _ => false,
    }
}

/// Whether `text` starts as vue-i18n links to a message, `@:key` or
/// `@.lower:key`.
fn is_linked(text: &str) -> bool {
    text.starts_with('@')
}

/// Whether `text` starts as Laravel writes a placeholder.
fn is_named(text: &str) -> bool {
    text.starts_with(':')
}

/// The placeholders and tags of a plain `text` that writes them in `style`, or
/// in any where that is not known.
fn placeholders(text: &str, style: Option<Style>) -> Vec<Range<usize>> {
    let kept = reef_memory::kept(text, Syntax::Plain, style).into_iter();
    let mut found: Vec<Range<usize>> = kept.map(|slot| slot.range).collect();
    if style.is_none() {
        found.extend(lenient(text).iter().map(|mark| mark.span().clone()));
    }
    found
}

/// The placeholders of a plain `text`, as they are written.
fn values(text: &str, style: Option<Style>) -> Vec<&str> {
    let found = merged(placeholders(text, style)).into_iter();
    found.filter_map(|range| text.get(range)).collect()
}

/// The links and mail addresses in `text`, each a word of it that
/// `lunarlight-prose` takes for one.
fn links(text: &str) -> Vec<Range<usize>> {
    let parts = |next: char| next.is_whitespace() || "<>{}()[]\"'|".contains(next);
    let words = text.split(parts).scan(0, |at, word| {
        let start = *at;
        // What parts two words is one character.
        let next = text
            .get(start + word.len()..)
            .and_then(|rest| rest.chars().next());
        *at = start + word.len() + next.map_or(0, char::len_utf8);
        Some((start, word))
    });
    let found = words.filter_map(|(start, word)| {
        let word = word.trim_end_matches(['.', ',', ':', ';', '!', '?']);
        let kind = kind(word, &Thresholds::default());
        matches!(kind, Kind::Url | Kind::Email).then(|| start..start + word.len())
    });
    found.collect()
}

/// The longest name of an HTML entity, `&CounterClockwiseContourIntegral;`.
const LONGEST_ENTITY: usize = 32;

/// The HTML entities in `text`: `&nbsp;`, `&#39;`.
fn entities(text: &str) -> Vec<Range<usize>> {
    let starts = text.match_indices('&').map(|(at, _)| at);
    let found = starts.filter_map(|at| {
        let (name, _) = text.get(at + 1..)?.split_once(';')?;
        let named = name.strip_prefix('#').unwrap_or(name);
        let is = !named.is_empty()
            && name.len() <= LONGEST_ENTITY
            && named.bytes().all(|byte| byte.is_ascii_alphanumeric());
        is.then(|| at..at + name.len() + 2)
    });
    found.collect()
}

/// `ranges` in their order, those that overlap or touch as one.
fn merged(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|range| (range.start, range.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// A text with parts of it taken out.
struct Taken<'t> {
    /// The text, with a mark in the place of each part.
    text: String,
    /// Each mark, and the part it stands for.
    parts: Vec<(char, &'t str)>,
}

impl<'t> Taken<'t> {
    /// `text` without `ranges`, which are in order and apart, each marked by
    /// a character `text` has not.
    ///
    /// # Errors
    ///
    /// That there are more of them than marks.
    fn of(text: &'t str, ranges: Vec<Range<usize>>) -> Result<Self, String> {
        let mut marks = ('\u{E000}'..='\u{F8FF}').filter(|mark| !text.contains(*mark));
        let mut taken = Self {
            text: String::new(),
            parts: Vec::new(),
        };
        let mut at = 0;
        for range in ranges {
            let mark = marks.next().ok_or("it has too many placeholders")?;
            let before = text.get(at..range.start).unwrap_or_default();
            taken.text.push_str(before);
            taken.text.push(mark);
            at = range.end;
            let part = text.get(range).unwrap_or_default();
            taken.parts.push((mark, part));
        }
        taken.text.push_str(text.get(at..).unwrap_or_default());
        Ok(taken)
    }

    /// `written`, with each part back in its place.
    fn restored(&self, written: &str) -> String {
        let mut text = String::new();
        for next in written.chars() {
            match self.parts.iter().find(|(mark, _)| *mark == next) {
                Some((_, part)) => text.push_str(part),
                None => text.push(next),
            }
        }
        text
    }
}

/// `written` from `text`, with a space after the link to a message that `text`
/// ends in, where `last` is what was kept last: vue-i18n reads the key of one
/// up to a space, and what was written after it would be part of it.
fn apart(mut written: String, text: &str, last: Option<&Range<usize>>) -> String {
    let link = last
        .filter(|range| range.end == text.len())
        .and_then(|range| text.get(range.clone()))
        .filter(|link| is_linked(link) && !written.ends_with(link));
    if let Some((link, at)) = link.and_then(|link| Some((link, written.rfind(link)?))) {
        written.insert(at + link.len(), ' ');
    }
    written
}

#[cfg(test)]
mod tests;
