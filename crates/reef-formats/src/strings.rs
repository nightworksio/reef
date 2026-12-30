//! `strings`: Apple's `.strings` files, which Reef reads and does not write.

use reef_model::{Catalog, Entry, Key, Locale, Message};

use crate::{Change, Error, File, Format, Order};

/// `"key" = "value";`, one after another, with C's comments between.
///
/// The comment right above a key, with no empty line between, is its
/// description, as `genstrings` writes it. A file may be UTF-16, which whoever
/// reads it decodes. Of two with one key, the last counts, as it does in the
/// app.
pub(crate) struct Strings;

impl Format for Strings {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        let mut entries: Vec<Entry> = Vec::new();
        for (key, value, description) in parse(file.text)? {
            entries.retain(|entry| entry.key.as_str() != key);
            entries.push(Entry {
                key: Key::new(key),
                message: Message::new(file.files.syntax, value),
                description,
                state: None,
                references: Vec::new(),
            });
        }
        Ok(vec![Catalog {
            path: file.place.path.clone(),
            locale: file.place.locale.clone(),
            namespace: None,
            entries,
        }])
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        String::new()
    }

    fn write_in(&self, _: &File<'_>, _: &[Change], _: Order<'_>) -> Result<String, Error> {
        Err(Error::ReadOnly)
    }
}

/// Each key with its value and the comment above it.
fn parse(text: &str) -> Result<Vec<(String, String, Option<String>)>, Error> {
    let mut reader = Reader {
        text,
        rest: text.trim_start_matches('\u{feff}'),
    };
    let mut found = Vec::new();
    loop {
        let comment = reader.space()?;
        if reader.rest.is_empty() {
            return Ok(found);
        }
        let key = reader.string()?;
        reader.space()?;
        let value = if reader.next_is(';') {
            // An old file may name a key alone, whose value is itself.
            key.clone()
        } else {
            reader.sign('=', "`=`")?;
            reader.space()?;
            let value = reader.string()?;
            reader.space()?;
            reader.sign(';', "`;`")?;
            value
        };
        found.push((key, value, comment));
    }
}

struct Reader<'t> {
    text: &'t str,
    rest: &'t str,
}

impl<'t> Reader<'t> {
    /// Reads space and comments, and answers the comment that ends right above
    /// what is next. Comments of `//` on lines that follow each other are one.
    fn space(&mut self) -> Result<Option<String>, Error> {
        let mut comment: Option<String> = None;
        let mut by_line = false;
        loop {
            let after = self.rest.trim_start();
            let lines = self
                .rest
                .get(..self.rest.len() - after.len())
                .unwrap_or_default()
                .matches('\n')
                .count();
            self.rest = after;
            if lines > 1 {
                comment = None;
            }
            if let Some(inside) = self.rest.strip_prefix("/*") {
                let Some((said, after)) = inside.split_once("*/") else {
                    return Err(self.expected("`*/`"));
                };
                comment = Some(said.trim().to_owned());
                by_line = false;
                self.rest = after;
            } else if let Some(inside) = self.rest.strip_prefix("//") {
                // The end of the line is the space before what is next.
                let end = inside.find('\n').unwrap_or(inside.len());
                let (said, after) = inside.split_at(end);
                let said = said.trim();
                comment = Some(match comment.take() {
                    Some(above) if by_line => format!("{above}\n{said}"),
                    _ => said.to_owned(),
                });
                by_line = true;
                self.rest = after;
            } else {
                return Ok(comment);
            }
        }
    }

    /// A key or a value: in quotes, or a word of letters and digits.
    fn string(&mut self) -> Result<String, Error> {
        if let Some(inside) = self.rest.strip_prefix('"') {
            return self.quoted(inside);
        }
        let word = self
            .rest
            .find(|character: char| !(character.is_alphanumeric() || "_$+/:.-".contains(character)))
            .unwrap_or(self.rest.len());
        if word == 0 {
            return Err(self.expected("a string"));
        }
        let (word, rest) = self.rest.split_at(word);
        self.rest = rest;
        Ok(word.to_owned())
    }

    fn quoted(&mut self, inside: &'t str) -> Result<String, Error> {
        let mut text = String::new();
        let mut high: Option<u32> = None;
        let mut characters = inside.char_indices();
        while let Some((at, character)) = characters.next() {
            match character {
                '"' => {
                    self.rest = inside.get(at + 1..).unwrap_or_default();
                    return Ok(text);
                }
                '\\' => {
                    let Some((_, escaped)) = characters.next() else {
                        break;
                    };
                    match escaped {
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        'r' => text.push('\r'),
                        'a' => text.push('\u{7}'),
                        'b' => text.push('\u{8}'),
                        'f' => text.push('\u{c}'),
                        'v' => text.push('\u{b}'),
                        'u' | 'U' => {
                            let digits: Vec<u32> = characters
                                .clone()
                                .take(4)
                                .map_while(|(_, digit)| digit.to_digit(16))
                                .collect();
                            match digits.as_slice() {
                                [_, _, _, _] => {
                                    characters.nth(3);
                                    let unit =
                                        digits.iter().fold(0, |unit, digit| unit * 16 + digit);
                                    // A character beyond the first plane is
                                    // two units, written one after another.
                                    let first = high.take();
                                    match unit {
                                        0xd800..=0xdbff => high = Some(unit),
                                        0xdc00..=0xdfff => {
                                            let pair = first.map(|first| {
                                                0x10000 + ((first - 0xd800) << 10) + (unit - 0xdc00)
                                            });
                                            text.extend(pair.and_then(char::from_u32));
                                        }
                                        _ => text.extend(char::from_u32(unit)),
                                    }
                                }
                                _ => text.push(escaped),
                            }
                        }
                        '0'..='7' => {
                            let mut code = escaped.to_digit(8).unwrap_or_default();
                            for _ in 0..2 {
                                let next = characters
                                    .clone()
                                    .next()
                                    .and_then(|(_, digit)| digit.to_digit(8));
                                let Some(digit) = next else {
                                    break;
                                };
                                characters.next();
                                code = code * 8 + digit;
                            }
                            text.extend(char::from_u32(code));
                        }
                        other => text.push(other),
                    }
                }
                _ => text.push(character),
            }
        }
        self.rest = "";
        Err(Error::at(
            self.text,
            self.text.len(),
            "the string does not end",
        ))
    }

    fn sign(&mut self, sign: char, what: &str) -> Result<(), Error> {
        if self.next_is(sign) {
            Ok(())
        } else {
            Err(self.expected(what))
        }
    }

    fn next_is(&mut self, sign: char) -> bool {
        let after = self.rest.strip_prefix(sign);
        self.rest = after.unwrap_or(self.rest);
        after.is_some()
    }

    fn expected(&self, what: &str) -> Error {
        let at = self.text.len() - self.rest.len();
        Error::at(self.text, at, format!("{what} was expected"))
    }
}
