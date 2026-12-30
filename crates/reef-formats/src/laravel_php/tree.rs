//! The array a PHP lang file returns, as `lunarlight-facts` reads it, with the
//! place of every part of it.

use std::collections::BTreeMap;
use std::ops::Range;

use lunarlight_facts::{Element, ExitKind, Kind, Quote, Value, php};

use crate::Error;

/// The array a file returns.
#[derive(Debug)]
pub(super) struct Source {
    pub(super) root: Array,
    /// Every literal of the file: its quotes and its text.
    pub(super) literals: Vec<(Quote, String)>,
}

/// An array, `[…]` or `array(…)`.
#[derive(Debug)]
pub(super) struct Array {
    /// From its first byte to the one after its closing bracket.
    pub(super) at: Range<usize>,
    /// The byte after its opening bracket.
    pub(super) open: usize,
    /// Its closing bracket.
    pub(super) close: usize,
    /// Whether it is written `array(…)`.
    pub(super) long: bool,
    pub(super) items: Vec<Item>,
}

/// One element of an array.
#[derive(Debug)]
pub(super) struct Item {
    /// From its key to the end of its value.
    pub(super) at: Range<usize>,
    /// Its key, as PHP reads it. None where PHP works it out when it runs.
    pub(super) name: Option<String>,
    /// Where its key is written, if it is.
    pub(super) key: Option<Range<usize>>,
    pub(super) value: Node,
}

/// What an element holds.
#[derive(Debug)]
pub(super) enum Node {
    /// A text, which is a message.
    Text {
        at: Range<usize>,
        quote: Quote,
        text: String,
    },
    /// More elements.
    Array(Array),
    /// PHP that Reef keeps as it is, and what it is.
    Kept {
        at: Range<usize>,
        what: &'static str,
    },
}

impl Source {
    /// Reads the array that `text` returns.
    ///
    /// # Errors
    ///
    /// When the text is not PHP, or returns no array.
    pub(super) fn parse(text: &str) -> Result<Self, Error> {
        let facts = php::read(text);
        if let Some(error) = facts.errors.first() {
            return Err(Error::at(text, error.at().start, error.to_string()));
        }
        let returned = facts
            .exits
            .iter()
            .find(|exit| exit.kind == ExitKind::Return && exit.within.is_none());
        let value = returned.and_then(|exit| exit.value.as_ref());
        let mut literals = Vec::new();
        if let Some(
            value @ Value {
                kind: Kind::Array(elements),
                ..
            },
        ) = value
        {
            return Ok(Self {
                root: Array::of(text, value, elements, &mut literals),
                literals,
            });
        }
        let at = returned.map_or(text.len(), |exit| exit.at.start);
        Err(Error::at(text, at, "a lang file returns an array"))
    }

    /// Every message, and every part that is kept.
    pub(super) fn messages(&self) -> Found<'_> {
        let mut found = Found::default();
        self.root.messages(&mut Vec::new(), &mut found);
        found
    }
}

/// The messages of a file, and what it keeps, each after the names that lead
/// to it.
#[derive(Debug, Default)]
pub(super) struct Found<'s> {
    pub(super) messages: Vec<(Vec<&'s str>, &'s str)>,
    pub(super) kept: Vec<Unread<'s>>,
}

/// A part of a file that is kept as it is.
#[derive(Debug)]
pub(super) struct Unread<'s> {
    /// The names that lead to it. None for an element whose key PHP works
    /// out when it runs.
    pub(super) path: Option<Vec<&'s str>>,
    /// The byte it starts at.
    pub(super) at: usize,
    pub(super) what: &'static str,
}

impl Array {
    /// Where the element is that the names `inside`, with dots between them,
    /// lead to or through.
    pub(super) fn leading(&self, inside: &str) -> Option<usize> {
        let leads = |item: &Item| {
            let rest = inside.strip_prefix(item.name.as_deref()?)?;
            (rest.is_empty() || rest.starts_with('.')).then_some(())
        };
        self.items.iter().position(|item| leads(item).is_some())
    }

    fn of(
        text: &str,
        value: &Value,
        elements: &[Element],
        literals: &mut Vec<(Quote, String)>,
    ) -> Self {
        let at = value.at.range();
        let written = text.get(at.clone()).unwrap_or_default();
        let long = !written.starts_with('[');
        let open = at.start + written.find(['[', '(']).map_or(0, |bracket| bracket + 1);
        let mut items = Vec::with_capacity(elements.len());
        // PHP numbers an element without a key one past the highest number
        // before it.
        let mut next = 0_i64;
        for element in elements {
            let key = element.key.as_ref();
            let name = match key.map(|key| &key.kind) {
                _ if element.spread => None,
                None => Some(next.to_string()),
                Some(Kind::Text(key)) => key.value().map(str::to_owned),
                Some(Kind::Number) => key.and_then(|key| key.at.text(text)).map(str::to_owned),
                Some(_) => None,
            };
            if let Some(Kind::Text(key)) = key.map(|key| &key.kind) {
                literals.extend(key.value().map(|value| (key.quote, value.to_owned())));
            }
            if let Some(number) = name.as_deref().and_then(integer) {
                next = next.max(number.saturating_add(1));
            }
            items.push(Item {
                at: element.at.range(),
                name,
                key: key.map(|key| key.at.range()),
                value: Node::of(text, &element.value, literals),
            });
        }
        Self {
            close: at.end.saturating_sub(1),
            at,
            open,
            long,
            items,
        }
    }

    /// The element PHP reads for `name`: the last that has it.
    pub(super) fn get(&self, name: &str) -> Option<(usize, &Item)> {
        let mut items = self.items.iter().enumerate();
        items.rfind(|(_, item)| item.name.as_deref() == Some(name))
    }

    fn messages<'s>(&'s self, path: &mut Vec<&'s str>, found: &mut Found<'s>) {
        let last: BTreeMap<&str, usize> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(at, item)| Some((item.name.as_deref()?, at)))
            .collect();
        for (at, item) in self.items.iter().enumerate() {
            let Some(name) = item.name.as_deref() else {
                found.kept.push(Unread {
                    path: None,
                    at: item.at.start,
                    what: "a key that PHP works out when it runs",
                });
                continue;
            };
            path.push(name);
            if last.get(name) == Some(&at) {
                match &item.value {
                    Node::Text { text, .. } => found.messages.push((path.clone(), text)),
                    Node::Array(array) => array.messages(path, found),
                    Node::Kept { at, what } => found.kept.push(Unread {
                        path: Some(path.clone()),
                        at: at.start,
                        what,
                    }),
                }
            } else {
                found.kept.push(Unread {
                    path: Some(path.clone()),
                    at: item.at.start,
                    what: "a key that is written again below",
                });
            }
            path.pop();
        }
    }
}

impl Node {
    fn of(text: &str, value: &Value, literals: &mut Vec<(Quote, String)>) -> Self {
        let at = value.at.range();
        let what = match &value.kind {
            Kind::Text(literal) => match literal.value() {
                Some(said) => {
                    literals.push((literal.quote, said.to_owned()));
                    return Self::Text {
                        at,
                        quote: literal.quote,
                        text: said.to_owned(),
                    };
                }
                None => "a text with PHP in it",
            },
            Kind::Array(elements) => {
                return Self::Array(Array::of(text, value, elements, literals));
            }
            Kind::Number => "a number",
            Kind::Boolean(_) => "`true` or `false`",
            Kind::Null => "`null`",
            Kind::Name => "a constant or a variable",
            Kind::Joined(_) => "texts joined by PHP",
            Kind::Call => "a call",
            _ => "PHP that is worked out when it runs",
        };
        Self::Kept { at, what }
    }
}

/// The number a key is, as PHP reads `'7'` and `7` as one key.
fn integer(name: &str) -> Option<i64> {
    let number: i64 = name.parse().ok()?;
    (number.to_string() == name).then_some(number)
}
