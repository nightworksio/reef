//! The reading of JSON into parts that hold its text.

use serde::de::DeserializeOwned;
use serde::de::IgnoredAny;

use super::{DEEPEST, Json, Member, Object, Style, Value};
use crate::Error;

impl<'t> Json<'t> {
    /// Reads a whole file.
    ///
    /// # Errors
    ///
    /// When it is not JSON, or its root is not an object.
    pub fn parse(text: &'t str) -> Result<Self, Error> {
        let mut reader = Reader { text, rest: text };
        let mark = text.len() - text.trim_start_matches('\u{feff}').len();
        reader.take(mark);
        reader.space();
        let before = reader.since(text);
        let root = reader.members(1, false)?;
        let after = reader.space();
        if !reader.rest.is_empty() {
            return Err(reader.expected("the end of the file"));
        }
        let style = Style::of(text, &root);
        Ok(Self {
            before,
            root,
            after,
            style,
        })
    }
}

struct Reader<'t> {
    text: &'t str,
    /// What is still to be read.
    rest: &'t str,
}

impl<'t> Reader<'t> {
    /// The members of an object, or the items of an array, which are named by
    /// their place.
    fn members(&mut self, depth: usize, array: bool) -> Result<Object<'t>, Error> {
        if depth > DEEPEST {
            return Err(self.expected("an object that is less deep"));
        }
        let (open, close, next) = if array {
            ('[', ']', "`,` or `]`")
        } else {
            ('{', '}', "`,` or `}`")
        };
        self.sign(open, if array { "`[`" } else { "`{`" })?;
        let mut members = Vec::new();
        loop {
            let before = self.space();
            if members.is_empty() && self.next_is(close) {
                return Ok(Object {
                    members,
                    end: before.into(),
                    array,
                });
            }
            let start = self.rest;
            let name = if array {
                members.len().to_string()
            } else {
                let (_, name) = self.value::<String>("a name in quotes")?;
                self.space();
                self.sign(':', "`:`")?;
                self.space();
                name
            };
            let mut member = Member {
                before: before.into(),
                written: self.since(start).into(),
                name,
                value: match self.rest.chars().next() {
                    Some('{') => Value::Object(self.members(depth + 1, false)?),
                    Some('[') => Value::Array(self.members(depth + 1, true)?),
                    Some('"') => {
                        let (written, text) = self.value("a string")?;
                        Value::Text(written.into(), text)
                    }
                    _ => Value::Other(self.value::<IgnoredAny>("a value")?.0),
                },
                after: self.space(),
            };
            if self.next_is(',') {
                members.push(member);
                continue;
            }
            self.sign(close, next)?;
            // What is after the last value is before the `}`, wherever the
            // last value will be.
            let end = std::mem::take(&mut member.after).into();
            members.push(member);
            return Ok(Object {
                members,
                end,
                array,
            });
        }
    }

    /// The next value, as it is written and as it is read.
    fn value<T: DeserializeOwned>(&mut self, what: &str) -> Result<(&'t str, T), Error> {
        let mut values = serde_json::Deserializer::from_str(self.rest).into_iter();
        let Some(Ok(value)) = values.next() else {
            return Err(self.expected(what));
        };
        Ok((self.take(values.byte_offset()), value))
    }

    fn sign(&mut self, sign: char, what: &str) -> Result<(), Error> {
        if self.next_is(sign) {
            Ok(())
        } else {
            Err(self.expected(what))
        }
    }

    /// Reads `sign`, if it is next.
    fn next_is(&mut self, sign: char) -> bool {
        let after = self.rest.strip_prefix(sign);
        self.rest = after.unwrap_or(self.rest);
        after.is_some()
    }

    fn space(&mut self) -> &'t str {
        let after = self.rest.trim_start_matches([' ', '\t', '\n', '\r']);
        self.take(self.rest.len() - after.len())
    }

    fn take(&mut self, length: usize) -> &'t str {
        let (taken, rest) = self.rest.split_at(length);
        self.rest = rest;
        taken
    }

    /// What was read since there was `rest` to read.
    fn since(&self, rest: &'t str) -> &'t str {
        let length = rest.len() - self.rest.len();
        rest.get(..length).unwrap_or_default()
    }

    fn expected(&self, what: &str) -> Error {
        let at = self.text.len() - self.rest.len();
        Error::at(self.text, at, format!("{what} was expected"))
    }
}
