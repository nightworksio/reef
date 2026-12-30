//! How a file of resources is laid out, so that what is added looks like what
//! is there, and what is taken out takes its line with it.

use std::ops::Range;

use reef_model::Key;

use lunarlight_messageformat::Category;
use lunarlight_xml::{Attribute, Element, Quote};

use super::{Kind, Resource, Resources, Texts, escape, refused, texts};
use crate::{Beside, Edits, Error};

/// The way a file is written.
pub(super) struct Layout<'d, 't> {
    text: &'t str,
    root: &'d Element<'t>,
    /// The end of a line.
    pub(super) nl: String,
    /// What is before a resource on its line.
    pub(super) indent: String,
    /// What an item is indented by within its resource.
    step: String,
    /// The quote around a value of an attribute.
    quote: Quote,
}

impl<'d, 't> Layout<'d, 't> {
    pub(super) fn of(resources: &'d Resources<'t>) -> Self {
        let text = resources.text;
        let root = &resources.root;
        let first = root.children().next();
        let indent = first
            .and_then(|first| leading(text, first.outer().start))
            .filter(|indent| !indent.is_empty())
            .unwrap_or("    ");
        let step = root
            .children()
            .filter(|child| matches!(Kind::of(child.name()), Some(Kind::Plurals | Kind::Array)))
            .find_map(|resource| {
                let item = resource.children().next()?;
                leading(text, item.outer().start)?
                    .strip_prefix(leading(text, resource.outer().start)?)
            })
            .filter(|step| !step.is_empty())
            .unwrap_or(indent);
        let quote = first
            .and_then(|first| first.attribute("name"))
            .map_or(Quote::Double, Attribute::quote);
        Self {
            text,
            root,
            nl: if text.contains("\r\n") { "\r\n" } else { "\n" }.to_owned(),
            indent: indent.to_owned(),
            step: step.to_owned(),
            quote,
        }
    }

    /// What to take out for the element at `range`: its line, when it is
    /// alone there.
    pub(super) fn line(&self, range: Range<usize>) -> Range<usize> {
        let text = self.text;
        let before = text.get(..range.start).unwrap_or_default();
        let start = before.rfind('\n').map_or(0, |end| end + 1);
        let alone = before.get(start..).is_some_and(is_blank);
        let after = text.get(range.end..).unwrap_or_default();
        match after.find('\n') {
            Some(end) if alone && after.get(..end).is_some_and(|rest| rest.trim().is_empty()) => {
                start..range.end + end + 1
            }
            _ => range,
        }
    }

    /// Makes a resource hold `wanted`.
    pub(super) fn update(
        &self,
        resource: &Resource<'_, '_>,
        wanted: &Texts<'_>,
        edits: &mut Edits,
    ) -> Result<(), Error> {
        if wanted.kind != resource.kind {
            let why = format!("it is a `<{}>` in the file", resource.kind.name());
            return Err(refused(wanted.key, &why));
        }
        let element = resource.element;
        let items: Vec<&Element<'_>> = texts(element, resource.kind).collect();
        // What each item is, and what it is to be.
        let mut kept: Vec<(&Element<'_>, &str, &str)> = Vec::new();
        let mut new: Vec<(Option<&str>, &str)> = Vec::new();
        match resource.kind {
            Kind::String => kept.extend(
                items
                    .first()
                    .map(|item| (*item, "", wanted.each.first().map_or("", |text| text.1))),
            ),
            Kind::Plurals => {
                let quantity =
                    |item: &Element<'_>| item.value("quantity").unwrap_or_default().to_owned();
                for (category, text) in &wanted.each {
                    let found = items
                        .iter()
                        .find(|item| Some(quantity(item).as_str()) == *category);
                    match found {
                        Some(item) => kept.push((item, category.unwrap_or_default(), text)),
                        None => new.push((*category, text)),
                    }
                }
            }
            Kind::Array => {
                for (at, (_, text)) in wanted.each.iter().enumerate() {
                    match items.get(at) {
                        Some(item) => kept.push((item, "", text)),
                        None => new.push((None, text)),
                    }
                }
            }
        }
        // The first item kept, in the file's order, unless the resource is
        // written anew: when no item is kept, or one has no text to change.
        let first = kept
            .iter()
            .map(|(item, ..)| *item)
            .min_by_key(|item| item.outer().start)
            .filter(|_| {
                !kept.iter().any(|(item, ..)| item.is_self_closing()) && !element.is_self_closing()
            });
        let Some(first) = first else {
            let indent = leading(self.text, element.outer().start).unwrap_or(&self.indent);
            let tag = self.text.get(element.start_tag()).unwrap_or_default();
            let open = format!(
                "{}>",
                tag.trim_end_matches("/>").trim_end_matches('>').trim_end()
            );
            let fresh = self.element(&open, wanted, indent)?;
            edits.replace(element.outer(), fresh);
            return Ok(());
        };
        for item in &items {
            if !kept.iter().any(|(kept, ..)| std::ptr::eq(*kept, *item)) {
                edits.replace(self.line(item.outer()), "");
            }
        }
        for (item, _, text) in &kept {
            if escape::text(self.text, item) != *text {
                let written = held(wanted.key, self.written(item, text))?;
                edits.replace(item.inner(), written);
            }
        }
        // Each new item goes beside those kept, as they are in the file.
        kept.sort_by_key(|(item, ..)| item.outer().start);
        for (category, text) in new {
            let wanted_rank = category.and_then(Category::named);
            let before = kept.iter().rfind(|(_, kept, _)| {
                category.is_none() || Category::named(kept).cmp(&wanted_rank).is_lt()
            });
            let item = held(wanted.key, self.item(category, text))?;
            let indent = |item: &Element<'_>| {
                leading(self.text, item.outer().start)
                    .map_or_else(|| self.step.clone(), str::to_owned)
            };
            // After the last kept item of an earlier category, or else before
            // the first kept item.
            let (beside, after) = before.map_or((first, false), |(kept, ..)| (*kept, true));
            let indent = indent(beside);
            let (at, written) = if after {
                (beside.outer().end, format!("{}{indent}{item}", self.nl))
            } else {
                (beside.outer().start, format!("{item}{}{indent}", self.nl))
            };
            edits.replace(at..at, written);
        }
        Ok(())
    }

    /// The tag that starts a new resource named `name`.
    pub(super) fn open(&self, kind: Kind, name: &str) -> String {
        format!("<{} name={}>", kind.name(), self.quoted(name))
    }

    /// A resource that starts with the tag `open`, whose line starts with
    /// `indent`.
    pub(super) fn element(
        &self,
        open: &str,
        wanted: &Texts<'_>,
        indent: &str,
    ) -> Result<String, Error> {
        let kind = wanted.kind.name();
        if wanted.kind == Kind::String {
            let text = wanted.each.first().map_or("", |text| text.1);
            let text = escape::written(text, escape::Style::Plain, true, ("", ""));
            let text = held(wanted.key, text)?;
            return Ok(format!("{open}{text}</{kind}>"));
        }
        let mut element = open.to_owned();
        for (category, text) in &wanted.each {
            let item = held(wanted.key, self.item(*category, text))?;
            element.push_str(&self.nl);
            element.push_str(indent);
            element.push_str(&self.step);
            element.push_str(&item);
        }
        Ok(format!("{element}{}{indent}</{kind}>", self.nl))
    }

    /// Puts the resource written `added` on a line of its own beside one that
    /// is there: what is written after that one on its line stays there.
    pub(super) fn put(&self, added: &str, beside: &Beside<&Resource<'_, '_>>, edits: &mut Edits) {
        let (at, before, after) = match beside {
            Beside::After(resource) => {
                let end = resource.element.outer().end;
                let rest = self.text.get(end..).unwrap_or_default();
                let line = rest.split('\n').next().unwrap_or_default();
                let line = line.trim_end();
                // A comment on the line is about the one before it.
                let own = line.trim_start().starts_with("<!--") && line.ends_with("-->");
                let at = if own { end + line.len() } else { end };
                (at, format!("{}{}", self.nl, self.indent), String::new())
            }
            Beside::Before(resource) => {
                let at = resource.element.outer().start;
                (at, String::new(), format!("{}{}", self.nl, self.indent))
            }
        };
        edits.replace(at..at, format!("{before}{added}{after}"));
    }

    /// Puts `added`, which starts each resource on a line of its own, after
    /// the last element.
    pub(super) fn add(&self, added: &str, edits: &mut Edits) {
        let root = self.root;
        if root.is_self_closing() {
            let tag = self.text.get(root.outer()).unwrap_or_default();
            let open = tag.trim_end_matches("/>").trim_end();
            edits.replace(
                root.outer(),
                format!("{open}>{added}{}</{}>", self.nl, root.name()),
            );
            return;
        }
        let at = root
            .children()
            .last()
            .map_or(root.inner().start, |last| last.outer().end);
        edits.replace(at..at, added);
    }

    fn item(&self, category: Option<&str>, text: &str) -> Option<String> {
        let text = escape::written(text, escape::Style::Plain, true, ("", ""))?;
        Some(match category {
            Some(category) => format!("<item quantity={}>{text}</item>", self.quoted(category)),
            None => format!("<item>{text}</item>"),
        })
    }

    /// The text of an element, written in its own style, with the space that
    /// was around it.
    fn written(&self, element: &Element<'_>, text: &str) -> Option<String> {
        let inner = self.text.get(element.inner()).unwrap_or_default();
        let trimmed = inner.trim_start();
        let before = inner.get(..inner.len() - trimmed.len()).unwrap_or_default();
        let after = trimmed.get(trimmed.trim_end().len()..).unwrap_or_default();
        let style = escape::style(self.text, element);
        let markup = !escape::escapes_markup(element);
        escape::written(text, style, markup, (before, after))
    }

    /// A value of an attribute, in quotes. The names Android allows and
    /// CLDR's categories have nothing XML escapes.
    fn quoted(&self, value: &str) -> String {
        format!("{quote}{value}{quote}", quote = self.quote.char())
    }
}

/// What was written for a text, or the refusal of one that could not be.
///
/// A text is written back only once it reads as itself, and the plainest
/// style always does, so no text is refused today. Should a text ever not,
/// it is refused, and never written wrong.
fn held(key: &Key, written: Option<String>) -> Result<String, Error> {
    match written {
        Some(written) => Ok(written),
        None => Err(refused(key, "Android cannot hold its text")),
    }
}

/// What is before `at` on its line, when that is only space.
fn leading(text: &str, at: usize) -> Option<&str> {
    let before = text.get(..at)?;
    let start = before.rfind('\n').map_or(0, |end| end + 1);
    before.get(start..).filter(|indent| is_blank(indent))
}

fn is_blank(text: &str) -> bool {
    text.chars()
        .all(|character| character == ' ' || character == '\t')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_that_cannot_be_written_is_refused() {
        let key = Key::new("a");
        assert_eq!(held(&key, Some("b".to_owned())), Ok("b".to_owned()));
        assert_eq!(
            held(&key, None).map_err(|error| error.to_string()),
            Err("`a` cannot be written: Android cannot hold its text".to_owned())
        );
    }
}
