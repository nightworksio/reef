//! JSON that keeps every byte: the tree under each format that is written in
//! it.
//!
//! Each part of the tree holds the text it was read from, so printing it gives
//! the file back. A change replaces, adds or takes out one part, and a later
//! change finds the parts an earlier one made.

mod read;
mod style;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use style::Style;

use crate::Beside;

/// The most objects within each other. Reading, writing and printing go one
/// call deeper for each.
const DEEPEST: usize = 128;

/// A JSON file whose root is an object.
#[derive(Debug, Clone)]
pub struct Json<'t> {
    /// What is before the root: a byte order mark, or space.
    before: &'t str,
    root: Object<'t>,
    after: &'t str,
    style: Style,
}

/// What a name in an object has.
#[derive(Debug, Clone)]
pub enum Value<'t> {
    /// A string, as it is written and what it says.
    Text(Cow<'t, str>, String),
    /// More names.
    Object(Object<'t>),
    /// An array, whose items are named by their place in it, from `0`.
    Array(Object<'t>),
    /// Anything else, as it is written.
    Other(&'t str),
}

/// An object.
#[derive(Debug, Clone, Default)]
pub struct Object<'t> {
    members: Vec<Member<'t>>,
    /// The space before its `}`.
    end: Cow<'t, str>,
    /// Whether it is an array, whose names are not written.
    array: bool,
}

/// Where the first name that is added on the way to a text goes.
#[derive(Debug, Clone)]
pub struct Spot {
    /// How many names lead to the object it is added to.
    depth: usize,
    /// The name of that object it goes beside.
    beside: Beside<String>,
    /// Whether that gives way to the order of the names, where they are in one.
    yields: bool,
}

/// The deepest object on the way to a text that is not there yet, which is
/// where the first of its names is added.
#[derive(Debug, Clone, Copy)]
pub struct Reach<'p> {
    path: &'p [String],
    depth: usize,
}

impl Reach<'_> {
    /// The name in that object that leads to the text at `other`, where one
    /// does.
    #[must_use]
    pub fn name(&self, other: &[String]) -> Option<String> {
        let inside = other.strip_prefix(self.path.get(..self.depth)?)?;
        inside.first().cloned()
    }

    /// The place `beside` a name of that object.
    #[must_use]
    pub const fn spot(&self, beside: Beside<String>) -> Spot {
        Spot {
            depth: self.depth,
            beside,
            yields: false,
        }
    }
}

#[derive(Debug, Clone)]
struct Member<'t> {
    /// The space before its name.
    before: Cow<'t, str>,
    /// Its name as it is written, with the colon and the space around that.
    written: Cow<'t, str>,
    /// Its name.
    name: String,
    value: Value<'t>,
    /// The space before the comma after it.
    after: &'t str,
}

impl<'t> Json<'t> {
    /// The object that is the whole file.
    #[must_use]
    pub const fn root(&self) -> &Object<'t> {
        &self.root
    }

    /// Every string in the file, after the names that lead to it. Those in
    /// arrays are left out.
    #[must_use]
    pub fn texts(&self) -> Vec<(Vec<&str>, &str)> {
        let mut texts = Vec::new();
        self.root.texts(&mut Vec::new(), &mut texts, false);
        texts
    }

    /// Every string in the file, after the names that lead to it, with those
    /// in arrays named by their place: `["a", "0"]`.
    #[must_use]
    pub fn all_texts(&self) -> Vec<(Vec<&str>, &str)> {
        let mut texts = Vec::new();
        self.root.texts(&mut Vec::new(), &mut texts, true);
        texts
    }

    /// Makes the value at `path` this text. The names that are missing on the
    /// way are added in the file's own style, and in its order if it has one.
    ///
    /// It answers whether it could: nothing is changed where the value, or one
    /// on the way to it, is of another kind. A `null` is a text not yet there.
    /// In an array, a text can take the place of an item, or come after the
    /// last.
    #[must_use]
    pub fn set(&mut self, path: &[&str], text: &str) -> bool {
        self.set_at(path, text, None)
    }

    /// As [`set`](Self::set), but the first name that is added goes at `spot`,
    /// where there is one, whatever order the names are in.
    #[must_use]
    pub fn set_at(&mut self, path: &[&str], text: &str, spot: Option<&Spot>) -> bool {
        let style = &self.style;
        let spot = spot.map(|spot| (spot.depth, spot));
        path.len() <= DEEPEST && self.root.set(path, text, style, &style.line, spot)
    }

    /// The deepest object on the way of `path` that is there, where a name is
    /// to be added to it. Nothing where the text is there, or an array or
    /// something else is on the way.
    #[must_use]
    pub fn reach<'p>(&self, path: &'p [String]) -> Option<Reach<'p>> {
        let mut object = &self.root;
        for (depth, name) in path.iter().enumerate() {
            object = match object.get(name) {
                Some(Value::Object(inner) | Value::Array(inner)) => inner,
                None if !object.array => return Some(Reach { path, depth }),
                _ => return None,
            };
        }
        None
    }

    /// As [`set`](Self::set), but when the last name is added, it comes right
    /// after `after`, which is beside it, unless the names are in order. It
    /// keeps what belongs together, such as i18next's plural forms, together.
    #[must_use]
    pub fn set_after(&mut self, path: &[&str], text: &str, after: Option<&str>) -> bool {
        let spot = after.map(|after| Spot {
            depth: path.len().saturating_sub(1),
            beside: Beside::After(after.to_owned()),
            yields: true,
        });
        self.set_at(path, text, spot.as_ref())
    }

    /// Puts the names that are added in order wherever the names already
    /// there are, even where there is one or none, which say nothing of their
    /// own. For a format whose files are always written sorted, as Xcode
    /// writes a String Catalog.
    pub fn keep_sorted(&mut self) {
        self.style.sorted = true;
    }

    /// Takes out what is at `path`, and the objects that leaves empty.
    pub fn remove(&mut self, path: &[&str]) {
        self.root.remove(path);
    }
}

impl<'t> Object<'t> {
    /// The value of a name. Of two with one name, the last counts, as it does
    /// in the apps that read the file.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value<'t>> {
        let member = self.members.iter().rfind(|member| member.name == name);
        member.map(|member| &member.value)
    }

    /// Its names and their values, in the file's order, and of two with one
    /// name the last.
    pub fn members(&self) -> impl Iterator<Item = (&str, &Value<'t>)> {
        let members = || {
            self.members
                .iter()
                .map(|member| member.name.as_str())
                .zip(0..)
        };
        let last: BTreeMap<&str, usize> = members().collect();
        members()
            .zip(&self.members)
            .filter(move |((name, at), _)| last.get(name) == Some(at))
            .map(|((name, _), member)| (name, &member.value))
    }

    fn texts<'s>(
        &'s self,
        path: &mut Vec<&'s str>,
        texts: &mut Vec<(Vec<&'s str>, &'s str)>,
        arrays: bool,
    ) {
        for (name, value) in self.members() {
            path.push(name);
            match value {
                Value::Text(_, text) => texts.push((path.clone(), text)),
                Value::Object(object) => object.texts(path, texts, arrays),
                Value::Array(items) if arrays => items.texts(path, texts, arrays),
                Value::Array(_) | Value::Other(_) => {}
            }
            path.pop();
        }
    }

    /// `around` is the space before the name this object belongs to, and `spot`
    /// where a name is added, so many objects further down.
    fn set(
        &mut self,
        path: &[&str],
        text: &str,
        style: &Style,
        around: &str,
        spot: Option<(usize, &Spot)>,
    ) -> bool {
        let Some((name, inside)) = path.split_first() else {
            return false;
        };
        let before = self.before(style, around);
        // An array has no gaps, so only the item after its last can be added.
        let next = self.members.len().to_string();
        let value = match self.members.iter_mut().rfind(|member| member.name == *name) {
            Some(member) => &mut member.value,
            None if self.array && *name != next => return false,
            None => {
                let here = spot.filter(|(depth, _)| *depth == 0);
                let here = here.map(|(_, spot)| spot);
                self.add(name, before.clone(), style, around, here)
            }
        };
        let spot = spot.and_then(|(depth, spot)| Some((depth.checked_sub(1)?, spot)));
        match value {
            Value::Object(object) | Value::Array(object) => {
                object.set(inside, text, style, &before, spot)
            }
            Value::Text(_, now) if inside.is_empty() && now == text => true,
            Value::Text(..) | Value::Other("null") if inside.is_empty() => {
                *value = Value::Text(style.quoted(text).into(), text.to_owned());
                true
            }
            Value::Other("null") => {
                let mut object = Object::default();
                let set = object.set(inside, text, style, &before, spot);
                *value = Value::Object(object);
                set
            }
            _ => false,
        }
    }

    /// Adds a name, which has no value yet, at `spot` if what that is beside is
    /// there.
    fn add(
        &mut self,
        name: &str,
        before: String,
        style: &Style,
        around: &str,
        spot: Option<&Spot>,
    ) -> &mut Value<'t> {
        if self.members.is_empty() {
            self.end = style.end(around).to_owned().into();
        }
        // One name is in any order, unless the file is known to be sorted, and
        // an array's are in theirs.
        let sorted = (self.members.len() > 1 || style.sorted)
            && !self.array
            && self.members.is_sorted_by_key(|member| &member.name);
        let place = self
            .members
            .binary_search_by_key(&name, |member| &member.name);
        let place = place.err().filter(|_| sorted);
        let named = |name: &str| self.members.iter().rposition(|member| member.name == name);
        let beside = spot.and_then(|spot| match &spot.beside {
            Beside::After(name) => named(name).map(|at| at + 1),
            Beside::Before(name) => named(name),
        });
        let at = if spot.is_some_and(|spot| spot.yields) {
            place.or(beside)
        } else {
            beside.or(place)
        };
        let at = at.unwrap_or(self.members.len());
        let mut before = before.into();
        if let (0, Some(first)) = (at, self.members.first_mut()) {
            std::mem::swap(&mut first.before, &mut before);
        }
        let written = if self.array {
            String::new()
        } else {
            style.quoted(name) + &style.colon
        };
        let member = Member {
            before,
            written: written.into(),
            name: name.to_owned(),
            value: Value::Other("null"),
            after: "",
        };
        &mut self.members.insert_mut(at, member).value
    }

    /// The space before a name that is added.
    fn before(&self, style: &Style, around: &str) -> String {
        match self.members.last() {
            Some(last) => style::line(&last.before).to_owned(),
            None => style.inside(around),
        }
    }

    /// Whether that leaves this object empty.
    fn remove(&mut self, path: &[&str]) -> bool {
        let Some((name, inside)) = path.split_first() else {
            return false;
        };
        let member = self.members.iter_mut().rfind(|member| member.name == *name);
        let gone = match member.map(|member| &mut member.value) {
            Some(Value::Object(object) | Value::Array(object)) if !inside.is_empty() => {
                object.remove(inside)
            }
            found => found.is_some() && inside.is_empty(),
        };
        if !gone {
            return false;
        }
        if self.array && self.members.last().is_some_and(|last| last.name != *name) {
            // The items after it keep their places, and so their names.
            if let Some(member) = self.members.iter_mut().find(|member| member.name == *name) {
                member.value = Value::Other("null");
            }
            return false;
        }
        let first = self.members.first().map(|member| member.before.clone());
        self.members.retain(|member| member.name != *name);
        if let (Some(before), Some(member)) = (first, self.members.first_mut()) {
            member.before = before;
        }
        self.members.is_empty()
    }
}

impl fmt::Display for Json<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}{}", self.before, self.root, self.after)
    }
}

impl fmt::Display for Object<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (open, close) = if self.array { ("[", "]") } else { ("{", "}") };
        f.write_str(open)?;
        for (at, member) in self.members.iter().enumerate() {
            let comma = if at > 0 { "," } else { "" };
            let Member {
                before,
                written,
                value,
                after,
                ..
            } = member;
            write!(f, "{comma}{before}{written}{value}{after}")?;
        }
        write!(f, "{}{close}", self.end)
    }
}

impl fmt::Display for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(written, _) => f.write_str(written),
            Self::Object(object) | Self::Array(object) => object.fmt(f),
            Self::Other(written) => f.write_str(written),
        }
    }
}
