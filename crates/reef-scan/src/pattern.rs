//! A key that is known in part: `errors.*`.

use std::fmt;

/// A key, or a set of keys of which a part is known. `*` in one stands for
/// any text, dots too.
///
/// A key written out in full is a pattern without a `*`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pattern {
    /// Text and `*` in turn, never two of one kind beside each other, and no
    /// empty text.
    parts: Vec<Part>,
}

/// One part of a [`Pattern`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Part {
    /// Text that is written out.
    Text(String),
    /// Any text.
    Any,
}

impl Pattern {
    /// The one key `key`.
    #[must_use]
    pub fn literal(key: &str) -> Self {
        Self::of(vec![Part::Text(key.to_owned())])
    }

    /// The pattern written `text`, in which `*` stands for any text.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut parts = Vec::new();
        for (at, piece) in text.split('*').enumerate() {
            if at > 0 {
                parts.push(Part::Any);
            }
            parts.push(Part::Text(piece.to_owned()));
        }
        Self::of(parts)
    }

    /// The pattern of `parts`, put in order.
    pub(crate) fn of(parts: Vec<Part>) -> Self {
        let mut tidy: Vec<Part> = Vec::new();
        for part in parts {
            match (tidy.last_mut(), part) {
                (_, Part::Text(text)) if text.is_empty() => {}
                (Some(Part::Text(before)), Part::Text(text)) => before.push_str(&text),
                (Some(Part::Any), Part::Any) => {}
                (_, part) => tidy.push(part),
            }
        }
        Self { parts: tidy }
    }

    /// The pattern with `before` in front of it: a namespace, or a prefix.
    #[must_use]
    pub fn prefixed(&self, before: &str) -> Self {
        let mut parts = vec![Part::Text(before.to_owned())];
        parts.extend(self.parts.iter().cloned());
        Self::of(parts)
    }

    /// The pattern of what is written out at its start and at its end, with
    /// `*` between them for all else: `a.*.b.*.c` is `a.*.c`. It matches every
    /// key the pattern does, and is what the code is sure of where a key is
    /// built in more than one step.
    #[must_use]
    pub(crate) fn outline(&self) -> Self {
        match self.parts.as_slice() {
            [first, _, .., last] if self.parts.contains(&Part::Any) => {
                let keep = |part: &Part| matches!(part, Part::Text(_)).then(|| part.clone());
                let parts = [keep(first), Some(Part::Any), keep(last)];
                Self::of(parts.into_iter().flatten().collect())
            }
            _ => self.clone(),
        }
    }

    /// The pattern with `text` behind it, and then any text: the keys that
    /// go on from it, as `friend` goes on to `friend_male` with `_`.
    #[must_use]
    pub fn then_any(&self, text: &str) -> Self {
        let mut parts = self.parts.clone();
        parts.extend([Part::Text(text.to_owned()), Part::Any]);
        Self::of(parts)
    }

    /// The key, where the pattern is one key.
    #[must_use]
    pub fn as_literal(&self) -> Option<&str> {
        match self.parts.as_slice() {
            [] => Some(""),
            [Part::Text(text)] => Some(text),
            _ => None,
        }
    }

    /// Whether no part of it is written out, so that it is any key at all.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.parts.iter().all(|part| *part == Part::Any)
    }

    /// The text every key it matches starts with.
    #[must_use]
    pub fn prefix(&self) -> &str {
        match self.parts.first() {
            Some(Part::Text(text)) => text,
            _ => "",
        }
    }

    /// Whether `key` is one of its keys.
    #[must_use]
    pub fn matches(&self, key: &str) -> bool {
        let mut parts = self.parts.as_slice();
        let mut rest = key;
        if let [Part::Text(first), after @ ..] = parts {
            let Some(after_first) = rest.strip_prefix(first.as_str()) else {
                return false;
            };
            (rest, parts) = (after_first, after);
        }
        // What is left starts with `*`, or is nothing.
        let [Part::Any, middle @ ..] = parts else {
            return rest.is_empty();
        };
        let middle = match middle {
            [inner @ .., Part::Text(last)] => {
                let Some(before_last) = rest.strip_suffix(last.as_str()) else {
                    return false;
                };
                rest = before_last;
                inner
            }
            _ => middle,
        };
        for part in middle {
            if let Part::Text(text) = part {
                let Some((_, after)) = rest.split_once(text.as_str()) else {
                    return false;
                };
                rest = after;
            }
        }
        true
    }
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for part in &self.parts {
            match part {
                Part::Text(text) => f.write_str(text)?,
                Part::Any => f.write_str("*")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_is_written_as_it_was_read() {
        for text in ["errors.*", "*.title", "a.*.b.*", "*", "", "key"] {
            assert_eq!(Pattern::parse(text).to_string(), text);
        }
        assert_eq!(Pattern::parse("a**b").to_string(), "a*b");
        assert_eq!(Pattern::literal("a*b").as_literal(), Some("a*b"));
        assert_eq!(Pattern::parse("a*b").as_literal(), None);
        assert_eq!(Pattern::parse("").as_literal(), Some(""));
    }

    #[test]
    fn a_pattern_matches_the_keys_it_stands_for() {
        let matches = |pattern: &str, key: &str| Pattern::parse(pattern).matches(key);
        assert!(matches("errors.*", "errors.not_found"));
        assert!(matches("errors.*", "errors.a.b"));
        assert!(matches("errors.*", "errors."));
        assert!(!matches("errors.*", "error"));
        assert!(matches("*.title", "page.title"));
        assert!(!matches("*.title", "page.titles"));
        assert!(matches("a.*.b.*.c", "a.x.b.y.c"));
        assert!(!matches("a.*.b.*.c", "a.x.y.c"));
        assert!(!matches("a*a", "a"));
        assert!(matches("a*a", "aa"));
        assert!(matches("key", "key"));
        assert!(!matches("key", "keys"));
        assert!(matches("*", "anything"));
        assert!(matches("*x*", "axb"));
        assert!(!matches("*x*", "ab"));
    }

    #[test]
    fn an_outline_keeps_the_start_and_the_end() {
        for (pattern, outline) in [
            ("a.*.b.*.c", "a.*.c"),
            ("a.*.b.*", "a.*"),
            ("*.b.*.c", "*.c"),
            ("a.*", "a.*"),
            ("*", "*"),
            ("a", "a"),
        ] {
            assert_eq!(Pattern::parse(pattern).outline().to_string(), outline);
        }
    }

    #[test]
    fn what_a_pattern_starts_with_and_whether_it_says_anything() {
        assert_eq!(Pattern::parse("errors.*").prefix(), "errors.");
        assert_eq!(Pattern::parse("*.title").prefix(), "");
        assert!(Pattern::parse("**").is_open());
        assert!(!Pattern::parse("*.a").is_open());
        let prefixed = Pattern::parse("*.b").prefixed("ns:");
        assert_eq!(prefixed, Pattern::parse("ns:*.b"));
        assert_eq!(Pattern::parse("*").prefixed(""), Pattern::parse("*"));
        let going_on = Pattern::literal("friend").then_any("_");
        assert!(going_on.matches("friend_male"));
        assert!(!going_on.matches("friend"));
        assert_eq!(going_on, Pattern::parse("friend_*"));
    }
}
