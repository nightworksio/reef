//! What Android makes of the XML of a string, and how a text is written so
//! that it makes that text again.
//!
//! aapt reads a string's characters after XML has read its references and
//! CDATA. A backslash escapes the character after it, and `\n`, `\t` and
//! `\uXXXX` stand for others. A `"` is not shown: it starts or ends a quoted
//! part. Outside one, a run of space is one space, and space at either end
//! is dropped. Markup, such as `<b>` or `<xliff:g>`, stays in the text as it
//! is written.

use std::fmt::Write;

use lunarlight_xml::{Doctype, Element, Node, is_char};

use crate::xml;

/// One part of a string as aapt reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece<'t> {
    /// A character, after XML.
    Char(char),
    /// A tag, as it is written.
    Tag(&'t str),
}

/// How the text of a string is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    /// With backslashes and XML's references.
    Plain,
    /// Between `"`, so that space and `'` are as they are.
    Quoted,
    /// In a `<![CDATA[…]]>`, so that `<` and `&` are as they are.
    CData,
}

/// The text of an element, as the app shows it.
pub(super) fn text(file: &str, element: &Element<'_>) -> String {
    decode(&pieces(file, element))
}

/// Whether the element stands for another resource, as `@string/name` and
/// `?attr/name` do, rather than holding a text.
pub(super) fn is_reference(file: &str, element: &Element<'_>) -> bool {
    let pieces = pieces(file, element);
    let mut characters = pieces.iter().skip_while(|piece| match piece {
        Piece::Char(character) => is_space(*character),
        Piece::Tag(_) => false,
    });
    matches!(characters.next(), Some(Piece::Char('@' | '?')))
}

/// How the element's text is written: the style of its own, which is kept
/// when it is changed.
pub(super) fn style(file: &str, element: &Element<'_>) -> Style {
    let written: Vec<&Node<'_>> = element
        .content()
        .iter()
        .filter(|node| !matches!(node, Node::Text(text) if text.as_str().trim().is_empty()))
        .collect();
    if let [Node::CData(_)] = written.as_slice() {
        return Style::CData;
    }
    let inner = file.get(element.inner()).unwrap_or_default().trim();
    if inner.len() > 1 && inner.starts_with('"') && inner.ends_with('"') {
        Style::Quoted
    } else {
        Style::Plain
    }
}

/// `text` as the XML between the tags of a string, in `style` where it can
/// be, with the space that was around it in `around`.
///
/// Markup in the text is written as markup, unless the element had its `<`
/// written as `&lt;`, which Android's `Html.fromHtml` reads instead. What is
/// written is read again, so the text it gives is always `text`.
pub(super) fn written(
    text: &str,
    style: Style,
    markup: bool,
    around: (&str, &str),
) -> Option<String> {
    let (before, after) = around;
    let mut tries = vec![(style, markup), (style, !markup)];
    tries.extend([(Style::Plain, markup), (Style::Plain, !markup)]);
    tries.into_iter().find_map(|(style, markup)| {
        let written = format!("{before}{}{after}", escaped(text, style, markup)?);
        let element = format!("<string>{written}</string>");
        let read = xml::root(&element, Doctype::Refused).ok()?;
        (decode(&pieces(&element, &read)) == text).then_some(written)
    })
}

/// Whether the element writes a `<` in its text as `&lt;`.
pub(super) fn escapes_markup(element: &Element<'_>) -> bool {
    element.children().next().is_none() && element.text().contains('<')
}

fn pieces<'t>(file: &'t str, element: &Element<'t>) -> Vec<Piece<'t>> {
    let mut pieces = Vec::new();
    add(file, element, &mut pieces);
    pieces
}

fn add<'t>(file: &'t str, element: &Element<'t>, pieces: &mut Vec<Piece<'t>>) {
    for node in element.content() {
        match node {
            Node::Element(inner) => {
                pieces.extend(file.get(inner.start_tag()).map(Piece::Tag));
                add(file, inner, pieces);
                let close = inner.end_tag().and_then(|end| file.get(end));
                pieces.extend(close.map(Piece::Tag));
            }
            Node::Text(text) | Node::CData(text) => {
                pieces.extend(text.as_str().chars().map(Piece::Char));
            }
            Node::Comment(_) | Node::Instruction(_) | Node::Doctype(_) => {}
        }
    }
}

/// What aapt makes of the pieces.
fn decode(pieces: &[Piece<'_>]) -> String {
    // Each character, and whether it is space that runs together with the
    // space around it.
    let mut characters: Vec<(char, bool)> = Vec::new();
    let mut quoted = false;
    let mut pieces = pieces.iter().peekable();
    while let Some(piece) = pieces.next() {
        let character = match piece {
            Piece::Tag(tag) => {
                characters.extend(tag.chars().map(|character| (character, false)));
                continue;
            }
            Piece::Char('"') => {
                quoted = !quoted;
                continue;
            }
            Piece::Char('\\') => {
                let Some(Piece::Char(escaped)) =
                    pieces.next_if(|next| matches!(next, Piece::Char(_)))
                else {
                    continue;
                };
                match escaped {
                    'n' => '\n',
                    't' => '\t',
                    'u' => {
                        let mut hex = String::new();
                        while hex.len() < 4 {
                            let digit = pieces.next_if(|next| {
                                matches!(next, Piece::Char(digit) if digit.is_ascii_hexdigit())
                            });
                            let Some(Piece::Char(digit)) = digit else {
                                break;
                            };
                            hex.push(*digit);
                        }
                        let code = u32::from_str_radix(&hex, 16).ok();
                        let character = code.and_then(char::from_u32).filter(|_| hex.len() == 4);
                        // What is not a character is read as it is written.
                        let Some(character) = character else {
                            let written = format!("u{hex}");
                            characters.extend(written.chars().map(|character| (character, false)));
                            continue;
                        };
                        character
                    }
                    other => *other,
                }
            }
            Piece::Char(character) if !quoted && is_space(*character) => {
                characters.push((' ', true));
                continue;
            }
            Piece::Char(character) => *character,
        };
        characters.push((character, false));
    }
    let mut text = String::new();
    let mut space = false;
    for (character, soft) in characters {
        if soft {
            space = !text.is_empty();
        } else {
            if space {
                text.push(' ');
                space = false;
            }
            text.push(character);
        }
    }
    text
}

/// `text` escaped for `style`, or none where the style cannot hold it.
fn escaped(text: &str, style: Style, markup: bool) -> Option<String> {
    let mut written = String::new();
    // Whether the last character written is a space that runs together with
    // one after it.
    let mut space = false;
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        let rest = characters.as_str();
        let tag = (markup && character == '<').then(|| tag(rest)).flatten();
        if let Some((tag, after)) = tag {
            written.extend(["<", tag, ">"]);
            characters = after.chars();
            space = false;
            continue;
        }
        let (first, last) = (written.is_empty(), rest.is_empty());
        let soft = style != Style::Quoted && character == ' ' && !first && !last && !space;
        space = soft;
        match character {
            _ if soft => written.push(' '),
            '\\' => written.push_str("\\\\"),
            '"' => written.push_str("\\\""),
            '\'' if style != Style::Quoted => written.push_str("\\'"),
            '\n' => written.push_str("\\n"),
            '\t' => written.push_str("\\t"),
            '@' | '?' if first => {
                written.push('\\');
                written.push(character);
            }
            '&' if style != Style::CData => written.push_str("&amp;"),
            '<' if style != Style::CData => written.push_str("&lt;"),
            '>' if style != Style::CData && written.ends_with("]]") => written.push_str("&gt;"),
            ' ' if style == Style::Quoted => written.push(' '),
            _ if is_space(character) || character.is_control() || !is_char(character) => {
                for unit in character.encode_utf16(&mut [0; 2]) {
                    // Writing to a `String` cannot fail.
                    let _ = write!(written, "\\u{unit:04x}");
                }
            }
            _ => written.push(character),
        }
    }
    match style {
        Style::Plain => Some(written),
        Style::Quoted => Some(format!("\"{written}\"")),
        Style::CData => (!written.contains("]]>")).then(|| format!("<![CDATA[{written}]]>")),
    }
}

/// What is in the tag that a `<` starts, and what is after the tag, where
/// `rest` after the `<` is one: `b>`, `/b>` or `xliff:g id="n">`.
fn tag(rest: &str) -> Option<(&str, &str)> {
    let first = rest.chars().next()?;
    if !(first.is_alphabetic() || matches!(first, '/' | '_')) {
        return None;
    }
    let (tag, after) = rest.split_at_checked(rest.find(['<', '>'])?)?;
    Some((tag, after.strip_prefix('>')?))
}

/// The space that runs together outside quotes.
const fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(inner: &str) -> String {
        let file = format!("<string>{inner}</string>");
        let element = xml::root(&file, Doctype::Refused).expect("it is XML");
        text(&file, &element)
    }

    #[test]
    fn a_string_is_read_as_aapt_reads_it() {
        for (inner, expected) in [
            ("Don\\'t", "Don't"),
            ("\"Don't\"", "Don't"),
            ("\\\"quoted\\\"", "\"quoted\""),
            ("a\\nb\\tc", "a\nb\tc"),
            ("\\@home \\?mark", "@home ?mark"),
            ("\\u00e9\\u0020", "é "),
            ("\\u00e9a", "éa"),
            ("\\u00zz", "u00zz"),
            ("\\uD800", "uD800"),
            ("  a \n\t  b  ", "a b"),
            ("\"  a  \"", "  a  "),
            ("<![CDATA[<b>Don\\'t</b>]]>", "<b>Don't</b>"),
            (
                "<b>bold</b> &amp; <xliff:g id=\"n\">%d</xliff:g><br/>",
                "<b>bold</b> & <xliff:g id=\"n\">%d</xliff:g><br/>",
            ),
            ("a\\", "a"),
            ("a\\<b/>", "a<b/>"),
            ("<!-- c -->a", "a"),
        ] {
            assert_eq!(read(inner), expected, "{inner}");
        }
    }

    #[test]
    fn a_reference_is_no_text() {
        let is = |inner: &str| {
            let file = format!("<string>{inner}</string>");
            is_reference(
                &file,
                &xml::root(&file, Doctype::Refused).expect("it is XML"),
            )
        };
        assert!(is(" @string/name"));
        assert!(is("?attr/name"));
        assert!(!is("\\@string/name"));
        assert!(!is("<b>@</b>"));
        assert!(!is("a"));
    }

    #[test]
    fn a_text_is_written_so_that_it_is_read_back() {
        let plain =
            |text: &str| written(text, Style::Plain, true, ("", "")).expect("it can be written");
        for (text, expected) in [
            ("Don't", "Don\\'t"),
            ("Say \"hi\"", "Say \\\"hi\\\""),
            ("a\nb\tc\\", "a\\nb\\tc\\\\"),
            ("@home ?", "\\@home ?"),
            ("?", "\\?"),
            (" a  b ", "\\u0020a \\u0020b\\u0020"),
            ("a & b < c ]]>", "a &amp; b &lt; c ]]&gt;"),
            ("<b>bold</b> <i>x", "&lt;b>bold&lt;/b> &lt;i>x"),
            ("<b>bold</b>", "<b>bold</b>"),
            ("<_b>x</_b>", "<_b>x</_b>"),
            ("a <b <i>x</i>", "a &lt;b <i>x</i>"),
            ("1 < 2 <3", "1 &lt; 2 &lt;3"),
            ("\r\u{1}\u{ffff}😀", "\\u000d\\u0001\\uffff😀"),
            ("", ""),
        ] {
            let written = plain(text);
            assert_eq!(written, expected, "{text}");
            assert_eq!(read(&written), text);
        }
    }

    #[test]
    fn a_text_keeps_the_style_of_its_string() {
        let write = |text: &str, style| {
            written(text, style, true, ("\n  ", "\n")).expect("it can be written")
        };
        assert_eq!(write("Don't  go", Style::Quoted), "\n  \"Don't  go\"\n");
        assert_eq!(
            write("<b>Don't</b>", Style::CData),
            "\n  <![CDATA[<b>Don\\'t</b>]]>\n"
        );
        assert_eq!(
            write("a < b & c", Style::CData),
            "\n  <![CDATA[a < b & c]]>\n"
        );
        assert_eq!(write("a]]>b", Style::CData), "\n  a]]&gt;b\n");
        assert_eq!(write("a]]><b>c", Style::CData), "\n  a]]&gt;&lt;b>c\n");
        assert_eq!(
            written("<b>x</b>", Style::Plain, false, ("", "")),
            Some("&lt;b>x&lt;/b>".to_owned())
        );
    }

    #[test]
    fn the_style_of_a_string_is_found() {
        let style_of = |inner: &str| {
            let file = format!("<string>{inner}</string>");
            style(
                &file,
                &xml::root(&file, Doctype::Refused).expect("it is XML"),
            )
        };
        assert_eq!(style_of(" <![CDATA[a]]> "), Style::CData);
        assert_eq!(style_of(" \"a\" "), Style::Quoted);
        assert_eq!(style_of("\""), Style::Plain);
        assert_eq!(style_of("a"), Style::Plain);
        let escapes = |inner: &str| {
            let file = format!("<string>{inner}</string>");
            escapes_markup(&xml::root(&file, Doctype::Refused).expect("it is XML"))
        };
        assert!(escapes("&lt;b>"));
        assert!(!escapes("<b>a</b>&lt;"));
        assert!(!escapes("a"));
    }
}
