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
/// than one byte stays, so that what follows keeps its line and column. A
/// comment that is not closed is left for the reader to say so.
fn uncommented(text: &str) -> Cow<'_, str> {
    const MARK: &str = "    ";
    let mut written = String::new();
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("{{--")
        && let Some((inside, after)) = comment.split_once("--}}")
    {
        written.push_str(before);
        written.push_str(MARK);
        written.extend(inside.chars().map(|character| match character {
            '\n' | '\r' => character,
            character if character.is_ascii() => ' ',
            character => character,
        }));
        written.push_str(MARK);
        rest = after;
    }
    if written.is_empty() {
        return Cow::Borrowed(text);
    }
    written.push_str(rest);
    Cow::Owned(written)
}

/// How far what a directive is given is followed, in bytes.
const FURTHEST: usize = 16 << 10;

/// How many directives that nothing closes in that far are passed over. Each
/// is followed to the end of it, so a file of nothing else would be read that
/// many times. After them, the rest of the text stays as it is.
const UNCLOSED: usize = 64;

/// `text` with a space for each quote and bracket in a comment of PHP in what
/// a directive is given.
fn unmarked(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut marks = Vec::new();
    let mut unclosed = 0;
    let mut from = 0;
    for (at, _) in text.match_indices('@') {
        if at < from {
            continue;
        }
        let Some(open) = opening(bytes, at) else {
            continue;
        };
        if let Some((end, found)) = commented(bytes, open) {
            marks.extend(found);
            from = end;
        } else {
            unclosed += 1;
            if unclosed == UNCLOSED {
                break;
            }
        }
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

/// Where the `(` is of the directive whose `@` is at `at`.
fn opening(bytes: &[u8], at: usize) -> Option<usize> {
    let mut rest = bytes.iter().enumerate().skip(at + 1).peekable();
    let word = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':');
    rest.next_if(|(_, byte)| word(**byte))?;
    let mut rest = rest
        .skip_while(|(_, byte)| word(**byte))
        .skip_while(|(_, byte)| matches!(byte, b' ' | b'\t'));
    let (open, byte) = rest.next()?;
    (*byte == b'(').then_some(open)
}

/// The byte after the `)` that closes the `(` at `open`, and where the quotes
/// and brackets are in the comments between them. None where nothing closes
/// it in [`FURTHEST`] bytes, and no byte after those is looked at.
fn commented(bytes: &[u8], open: usize) -> Option<(usize, Vec<usize>)> {
    let within = bytes.get(open..)?;
    let within = within.get(..FURTHEST).unwrap_or(within);
    let mut marks = Vec::new();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut from = 0;
    for (at, byte) in within.iter().enumerate() {
        if at < from {
            continue;
        }
        let next = within.get(at + 1);
        let comment = match (quote, byte) {
            (Some(_), b'\\') => {
                // The character after a backslash is the text's.
                from = at + 2;
                None
            }
            (Some(mark), byte) if mark == *byte => {
                quote = None;
                None
            }
            (None, b'\'' | b'"') => {
                quote = Some(*byte);
                None
            }
            (None, b'(' | b'[') => {
                depth += 1;
                None
            }
            (None, b')' | b']') => {
                depth -= 1;
                if depth == 0 {
                    return Some((open + at + 1, marks));
                }
                None
            }
            (None, b'/') if next == Some(&b'*') => Some(("/*", "*/")),
            (None, b'/') if next == Some(&b'/') => Some(("//", "\n")),
            // `#[` starts an attribute.
            (None, b'#') if next != Some(&b'[') => Some(("#", "\n")),
            _ => None,
        };
        if let Some((opens, closes)) = comment {
            let start = at + opens.len();
            let rest = within.get(start..).unwrap_or_default();
            let length = before(rest, closes.as_bytes());
            let found = marked(rest.get(..length).unwrap_or_default());
            marks.extend(found.map(|mark| open + start + mark));
            from = start + length + closes.len();
        }
    }
    None
}

/// How many bytes of `bytes` are before `end`, or all of them.
fn before(bytes: &[u8], end: &[u8]) -> usize {
    let mut windows = bytes.windows(end.len());
    windows
        .position(|window| window == end)
        .unwrap_or(bytes.len())
}

/// Where the quotes and brackets are in `comment`. One with an echo in it may
/// be no comment, but the text a directive that Blade does not know is given,
/// and is left as it is.
fn marked(comment: &[u8]) -> impl Iterator<Item = usize> {
    let has = |mark: &[u8]| before(comment, mark) < comment.len();
    let comment = if has(b"{{") || has(b"{!!") {
        &[]
    } else {
        comment
    };
    let mark = |byte: u8| matches!(byte, b'\'' | b'"' | b'(' | b')' | b'[' | b']');
    let found = comment.iter().enumerate();
    found.filter_map(move |(at, byte)| mark(*byte).then_some(at))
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
        for (text, expected) in [
            // `/*/` closes nothing, and what closes one opens no other.
            ("@x(/*/ ' */ $a) '", "@x(/*/   */ $a) '"),
            ("@x(/* ' *// 2, $b) // '", "@x(/*   *// 2, $b) // '"),
            ("@x(#'\n$c, '#(') '", "@x(# \n$c, '#(') '"),
            (
                "@x([1, [2]], /* ( */ 3) @_y::z\t(/*)*/)",
                "@x([1, [2]], /*   */ 3) @_y::z\t(/* */)",
            ),
        ] {
            assert_eq!(plain(text), expected);
        }
        for same in [
            "",
            "@",
            "@(/*'*/)",
            "@a-(/*'*/)",
            "@a",
            "me@example.com // it's",
            "@lang('a' // it's",
            "@lang('a\\",
            "@lang( /* it's",
            "@media (a) { b: url(//c.d/e) } // it's",
            "@x(//a.b/{{ __('c') }}\n)",
            "@x(//a.b/{!! __('c') !!}\n)",
            "@x('me@y(/*a*/)' /* b */)",
        ] {
            assert!(matches!(plain(same), Cow::Borrowed(_)), "{same}");
        }
    }

    #[test]
    fn no_byte_past_the_window_is_read() {
        // A comment that closes inside it, and its directive with its last
        // byte.
        let filled = |length: usize| format!("@a(/*{}'*/)", " ".repeat(length));
        let most = FURTHEST - "(/*'*/)".len();
        let (last, past) = (filled(most), filled(most + 1));
        let blank = last.replace('\'', " ");
        assert_eq!(plain(&last), blank);
        assert_eq!(
            commented(last.as_bytes(), 2),
            Some((last.len(), vec![5 + most]))
        );
        assert_eq!(plain(&past), past);
        assert_eq!(commented(past.as_bytes(), 2), None);
        // Comments that close after it, or never do.
        for open in ["/*", "//", "#"] {
            let text = format!("@a({open}{}'*/\n)", " ".repeat(FURTHEST));
            assert_eq!(commented(text.as_bytes(), 2), None, "{open}");
            let never = text.get(..FURTHEST).unwrap_or_default();
            assert_eq!(commented(never.as_bytes(), 2), None, "{open}");
        }
    }

    #[test]
    fn directives_that_nothing_closes_are_not_followed_without_end() {
        // The innermost is closed, and those around it are not.
        let text = |unclosed: usize| format!("{}) @b(/*'*/)", "@a( ".repeat(unclosed + 1));
        assert!(plain(&text(UNCLOSED - 1)).ends_with("@b(/* */)"));
        assert_eq!(plain(&text(UNCLOSED)), text(UNCLOSED));
        // A file made to have each of them read to its end.
        for piece in ["@a(/*", "@a(//", "@a(#", "@a(", "@a('", "{{--", "@a(/*{{"] {
            let text = piece.repeat(400_000);
            assert_eq!(plain(&text), text, "{piece}");
        }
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
        assert_eq!(view("Modules/views/a.blade.php").as_deref(), Some("a"));
        assert_eq!(view("resources/reviews/a.blade.php"), None);
        assert_eq!(view("resources/views/a.php"), None);
    }
}
