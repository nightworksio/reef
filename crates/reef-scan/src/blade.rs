//! Blade templates: what a view is called, and the comments in them.
//!
//! `lunarlight-facts` reads a template, but takes two comments for something
//! else, so [`plain`] takes them out first:
//!
//! - It looks for the bracket that closes a directive outside texts, but not
//!   outside comments. The apostrophe in `@props(['name', // the control's
//!   name` starts a text, and the rest of the template is read as PHP.
//! - Between the attributes of a component, `{{-- … --}}` is read as an echo.

use std::borrow::Cow;
use std::ops::Range;

/// The name of the view at `path`, as Laravel names it: `checkout.summary`
/// for `resources/views/checkout/summary.blade.php`, and `tax::page` for a
/// module's.
pub(crate) fn view(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').collect();
    let views = parts.iter().rposition(|part| *part == "views")?;
    let name = parts.get(views + 1..)?.join(".");
    let name = name.strip_suffix(".blade.php")?;
    let module = match parts.as_slice() {
        ["Modules", module, ..] if views > 1 => Some(module.to_lowercase()),
        _ => None,
    };
    Some(match module {
        Some(module) => format!("{module}::{name}"),
        None => name.to_owned(),
    })
}

/// How far what a directive is given is followed. Each one that nothing
/// closes is followed this far again.
const FURTHEST: usize = 16 * 1024;

/// `text` without its comments, and with a space for each quote and bracket
/// in a comment of PHP in what a directive is given. Every other character is
/// where it was.
pub(crate) fn plain(text: &str) -> Cow<'_, str> {
    match uncommented(text) {
        Cow::Borrowed(text) => unmarked(text),
        Cow::Owned(text) => Cow::Owned(unmarked(&text).into_owned()),
    }
}

/// `text` with spaces for what is in `{{-- … --}}`, as Blade takes those out
/// before it reads anything else. Lines stay lines, and a character of more
/// than one byte stays, so that what follows keeps its line and column.
fn uncommented(text: &str) -> Cow<'_, str> {
    let mut written = String::new();
    let mut rest = text;
    while let Some((before, comment, after)) = comment(rest) {
        written.push_str(before);
        written.extend(comment.chars().map(|character| match character {
            '\n' | '\r' => character,
            character if character.is_ascii() => ' ',
            character => character,
        }));
        rest = after;
    }
    if written.is_empty() {
        return Cow::Borrowed(text);
    }
    written.push_str(rest);
    Cow::Owned(written)
}

/// The first comment in `text`, with what is before and after it. One that is
/// not closed is left for the reader to say so.
fn comment(text: &str) -> Option<(&str, &str, &str)> {
    let start = text.find("{{--")?;
    let inner = start + "{{--".len();
    let end = inner + text.get(inner..)?.find("--}}")? + "--}}".len();
    Some((text.get(..start)?, text.get(start..end)?, text.get(end..)?))
}

/// `text` with a space for each quote and bracket in a comment of PHP in what
/// a directive is given.
fn unmarked(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut marks = Vec::new();
    let mut at = 0;
    while let Some(found) = text.get(at..).and_then(|rest| rest.find('@')) {
        let name = at + found + 1;
        let rest = bytes.get(name..).unwrap_or_default();
        let word = |byte: &&u8| byte.is_ascii_alphanumeric() || matches!(**byte, b'_' | b':');
        let word = rest.iter().take_while(word).count();
        let blank = |byte: &&u8| matches!(**byte, b' ' | b'\t');
        let blanks = rest.iter().skip(word).take_while(blank).count();
        let open = name + word + blanks;
        let given = (word > 0 && bytes.get(open) == Some(&b'('))
            .then(|| commented(bytes, open))
            .flatten();
        at = match given {
            Some((end, found)) => {
                marks.extend(found);
                end
            }
            None => name,
        };
    }
    if marks.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut written = String::with_capacity(text.len());
    let mut rest = 0;
    for mark in marks {
        written.push_str(text.get(rest..mark).unwrap_or_default());
        written.push(' ');
        rest = mark + 1;
    }
    written.push_str(text.get(rest..).unwrap_or_default());
    Cow::Owned(written)
}

/// The byte after the `)` that closes the `(` at `open`, and where the quotes
/// and brackets are in the comments between them.
fn commented(bytes: &[u8], open: usize) -> Option<(usize, Vec<usize>)> {
    let mut marks = Vec::new();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut at = open;
    while at < open + FURTHEST {
        let byte = *bytes.get(at)?;
        let next = bytes.get(at + 1);
        at += 1;
        match (quote, byte) {
            // The character after a backslash is the text's.
            (Some(_), b'\\') => at += 1,
            (Some(mark), _) if mark == byte => quote = None,
            (None, b'\'' | b'"') => quote = Some(byte),
            (None, b'(' | b'[') => depth += 1,
            (None, b')' | b']') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some((at, marks));
                }
            }
            (None, b'/') if next == Some(&b'*') => {
                let end = until(bytes, at, b"*/");
                marks.extend(marked(bytes, at..end));
                at = end;
            }
            // `#[` starts an attribute.
            (None, b'/' | b'#')
                if (byte == b'/' && next == Some(&b'/'))
                    || (byte == b'#' && next != Some(&b'[')) =>
            {
                let end = until(bytes, at, b"\n");
                marks.extend(marked(bytes, at..end));
                at = end;
            }
            _ => {}
        }
    }
    None
}

/// Where `end` is next from `at`, or the end.
fn until(bytes: &[u8], at: usize, end: &[u8]) -> usize {
    let rest = bytes.get(at..).unwrap_or_default();
    let found = rest.windows(end.len()).position(|window| window == end);
    found.map_or(bytes.len(), |found| at + found)
}

/// Where the quotes and brackets are in the comment at `comment`. One with an
/// echo in it may be no comment, but the text a directive that Blade does not
/// know is given, and is left as it is.
fn marked(bytes: &[u8], comment: Range<usize>) -> Vec<usize> {
    let written = bytes.get(comment.clone()).unwrap_or_default();
    if until(written, 0, b"{{").min(until(written, 0, b"{!!")) < written.len() {
        return Vec::new();
    }
    let mark = |byte: &u8| matches!(byte, b'\'' | b'"' | b'(' | b')' | b'[' | b']');
    let found = comment.zip(written).filter(|(_, byte)| mark(byte));
    found.map(|(at, _)| at).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_in_what_a_directive_is_given_holds_no_quote_or_bracket() {
        for (text, expected) in [
            (
                "@props([\n 'a', // it's (é\n 'b' => '// it\\'s', # don't]\n 'c' /* \"x) */ ]) it's // it's",
                "@props([\n 'a', // it s  é\n 'b' => '// it\\'s', # don t \n 'c' /*  x  */ ]) it's // it's",
            ),
            (
                "@x (#[A('b')] $c) // ' @y(// '\n)",
                "@x (#[A('b')] $c) // ' @y(//  \n)",
            ),
        ] {
            assert_eq!(plain(text), expected);
            assert_eq!(text.len(), expected.len());
        }
        for same in [
            "",
            "@",
            "me@example.com // it's",
            "@lang('a' // it's",
            "@lang('a\\",
            "@lang( /* it's",
            "@media (a) { b: url(//c.d/e) } // it's",
            "@x(//a.b/{{ __('c') }}\n)",
            "@x(//a.b/{!! __('c') !!}\n)",
        ] {
            assert!(matches!(plain(same), Cow::Borrowed(_)), "{same}");
        }
        let long = format!("@a({} // it's\n)", " ".repeat(FURTHEST));
        assert_eq!(plain(&long), long);
    }

    #[test]
    fn a_comment_of_blade_is_blank() {
        for (text, expected) in [
            ("{{----}}", "        "),
            (
                "a{{-- it's\r\n\u{e9} > --}}b{{--x--}}",
                "a         \r\n\u{e9}       b         ",
            ),
            ("{{-- a --}}@x( // it's\n)", "           @x( // it s\n)"),
        ] {
            assert_eq!(plain(text), expected);
            assert_eq!(text.len(), expected.len());
        }
        for same in ["{{--", "{{--}}", "{{ $a-- }}", "--}} {{-- it's"] {
            assert!(matches!(plain(same), Cow::Borrowed(_)), "{same}");
        }
    }

    #[test]
    fn a_view_is_named_as_laravel_names_it() {
        assert_eq!(
            view("resources/views/checkout/summary.blade.php").as_deref(),
            Some("checkout.summary")
        );
        assert_eq!(
            view("Modules/Tax/resources/views/page.blade.php").as_deref(),
            Some("tax::page")
        );
        assert_eq!(view("views/a.blade.php").as_deref(), Some("a"));
        assert_eq!(view("resources/reviews/a.blade.php"), None);
        assert_eq!(view("resources/views/a.php"), None);
    }
}
