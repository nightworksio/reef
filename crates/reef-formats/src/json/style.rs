//! How a JSON file is written, for what is added to it.

use super::Object;

/// What a file does between its parts and in its strings.
#[derive(Debug, Clone)]
pub(super) struct Style {
    /// What is before the `}` of the root: a line's end, or nothing when the
    /// file is one line.
    pub(super) line: String,
    /// What one object within another adds to that.
    indent: String,
    /// What is between a name and its value.
    pub(super) colon: String,
    /// Whether what is not ASCII is escaped, as PHP does.
    ascii: bool,
    /// Whether a slash is, as PHP does too.
    slashes: bool,
    /// Whether names are added in order wherever they are in order.
    pub(super) sorted: bool,
}

impl Style {
    pub(super) fn of(text: &str, root: &Object<'_>) -> Self {
        let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let first = root.members.first();
        let (line, indent) = match first.map(|member| line(&member.before)) {
            None => (end, "  "),
            Some(before) => before
                .strip_prefix(end)
                .map_or(("", before), |indent| (end, indent)),
        };
        let colon = first.and_then(|member| Some(member.written.rsplit_once('"')?.1));
        Self {
            line: line.to_owned(),
            indent: indent.to_owned(),
            colon: colon.unwrap_or(": ").to_owned(),
            ascii: text.is_ascii() && text.contains("\\u"),
            slashes: text.contains("\\/"),
            sorted: false,
        }
    }

    /// What is before the names of an object, when `around` is before its own.
    pub(super) fn inside(&self, around: &str) -> String {
        if around.contains('\n') {
            around.to_owned() + &self.indent
        } else {
            self.indent.clone()
        }
    }

    /// What is before the `}` of such an object.
    pub(super) fn end<'s>(&'s self, around: &'s str) -> &'s str {
        if around.contains('\n') {
            around
        } else {
            &self.indent
        }
    }

    /// `text` as this file writes a string.
    pub(super) fn quoted(&self, text: &str) -> String {
        let mut quoted = serde_json::Value::from(text).to_string();
        if self.slashes {
            quoted = quoted.replace('/', "\\/");
        }
        if !self.ascii {
            return quoted;
        }
        let mut ascii = String::new();
        for character in quoted.chars() {
            if character.is_ascii() {
                ascii.push(character);
            } else {
                let units = character.encode_utf16(&mut [0; 2]).to_vec();
                ascii.extend(units.iter().map(|unit| format!("\\u{unit:04x}")));
            }
        }
        ascii
    }
}

/// The last line's end in `space` with what is after it, so that an empty line
/// above a name is not repeated above the next.
pub(super) fn line(space: &str) -> &str {
    let end = space.rfind("\r\n").or_else(|| space.rfind('\n'));
    space.get(end.unwrap_or_default()..).unwrap_or_default()
}
