//! Text from the project, as it is safe to print to a terminal.
//!
//! The names of a project's directories and files are anyone's to choose. A
//! name with `ESC` in it can move the cursor, recolour the terminal or set
//! its title, and one with a right-to-left override shows the rest of its line
//! backwards. Everything `reef` prints goes through [`lines`], and a name in
//! the middle of a line through [`value`] as well.
//!
//! The characters escaped are those lunarlight-doctor's text report escapes,
//! so a name reads the same in both. A name in any script stays as it is.

use std::fmt::Write as _;
use std::ops::RangeInclusive;

/// The characters that show as nothing and still change what a reader sees,
/// as lunarlight-doctor lists them.
const INVISIBLE: [RangeInclusive<char>; 12] = [
    // The soft hyphen.
    '\u{ad}'..='\u{ad}',
    // The Arabic letter mark, which turns the direction of text.
    '\u{61c}'..='\u{61c}',
    // The Mongolian vowel separator.
    '\u{180e}'..='\u{180e}',
    // Zero-width spaces and joiners, and the left-to-right and right-to-left
    // marks.
    '\u{200b}'..='\u{200f}',
    // The line and paragraph separators, and the embeddings and overrides
    // that turn the direction of the text after them.
    '\u{2028}'..='\u{202e}',
    // The word joiner, the invisible operators and the isolates.
    '\u{2060}'..='\u{206f}',
    // The byte order mark.
    '\u{feff}'..='\u{feff}',
    // The interlinear annotation marks.
    '\u{fff9}'..='\u{fffb}',
    // The format controls of Egyptian hieroglyphs.
    '\u{13430}'..='\u{1343f}',
    // The format controls of shorthand.
    '\u{1bca0}'..='\u{1bca3}',
    // The format controls of musical notation.
    '\u{1d173}'..='\u{1d17a}',
    // The tag characters, which spell text nobody sees.
    '\u{e0000}'..='\u{e007f}',
];

/// Whether `character` is printed as its escape: a control character (C0,
/// `DEL` and C1), or one of [`INVISIBLE`].
fn escaped(character: char) -> bool {
    character.is_control() || INVISIBLE.iter().any(|range| range.contains(&character))
}

/// `text` with every character [`escaped`] written as its escape, such as
/// `\u{1b}`, a line break too: a name never starts a line of its own.
pub(crate) fn value(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for character in text.chars() {
        if escaped(character) {
            // Writing to a `String` cannot fail.
            let _ = write!(shown, "{}", character.escape_default());
        } else {
            shown.push(character);
        }
    }
    shown
}

/// `text`, which `reef` wrote, with its own line breaks kept and everything
/// else [`escaped`].
pub(crate) fn lines(text: &str) -> String {
    let lines: Vec<String> = text.split('\n').map(value).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::{lines, value};

    #[test]
    fn what_could_drive_a_terminal_is_escaped() {
        assert_eq!(
            value("\u{1b}]0;pwned\u{7}\u{202e}a\u{9b}b\u{7f}\u{2066}\u{2069}\r\n"),
            "\\u{1b}]0;pwned\\u{7}\\u{202e}a\\u{9b}b\\u{7f}\\u{2066}\\u{2069}\\r\\n"
        );
        assert_eq!(lines("a\u{1b}[2J\nb"), "a\\u{1b}[2J\nb");
    }

    #[test]
    fn a_name_in_any_script_is_as_it_is() {
        for name in ["über", "設定", "ملف", "Ελληνικά", "lang/{locale}/*.php"] {
            assert_eq!(value(name), name);
        }
    }
}
