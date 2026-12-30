//! `email`: email templates, MJML and plain text, a message for each block.
//!
//! A template ending in `.mjml` is read as MJML, by `lunarlight-xml`, so it is
//! read as XML: a `<br>` must be `<br/>`, and `&nbsp;` `&#160;`. Its
//! `<mj-title>` is the message `title`, its `<mj-preview>` the preheader,
//! `preheader`, and the text of each `<mj-text>`, `<mj-button>`,
//! `<mj-navbar-link>`, `<mj-accordion-title>`, `<mj-accordion-text>` and
//! `<mj-social-element>`, and the `alt` of each `<mj-image>`, are `1`, `2`,
//! … in order. Within an `<mj-text>`, each paragraph, heading, list item and
//! cell is a message of its own. A message's text is what it says, its
//! references read; a tag within it, such as `<a href="…">` or `<b>`, is a
//! placeholder, and so is its text when it is `<code>`.
//!
//! Any other template is read as plain text. Lines at its start that say
//! `Subject:` or `Preheader:` are the messages `subject` and `preheader`, and
//! each paragraph after them is `1`, `2`, …, with its lines as `\n`.
//!
//! In both, what a template engine fills in, `{{ name }}`, `{!! … !!}`,
//! `{% … %}`, `{# … #}`, `<% … %>`, `*|NAME|*` and Blade's `@if (…)`, is a
//! placeholder, and so is an address in plain text. A template in HTML is
//! not read yet.

mod mjml;
mod plain;

use std::collections::BTreeMap;

use reef_model::{Catalog, Locale};

use crate::document::{self, Document};
use crate::{Change, Error, File, Format, Order};

/// Email templates.
pub(crate) struct Email;

/// The kind of template `file` is, by the end of its name.
fn kind(file: &File<'_>) -> &'static dyn Document {
    if crate::document::extension(file, "mjml") {
        &mjml::Mjml
    } else {
        &plain::Plain
    }
}

impl Format for Email {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        document::read(kind(file), file)
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        String::new()
    }

    fn write_in(&self, file: &File<'_>, changes: &[Change], _: Order<'_>) -> Result<String, Error> {
        document::write(kind(file), file, changes)
    }

    fn start(&self, source: &File<'_>, _: &Locale) -> String {
        source.text.to_owned()
    }
}

/// What opens and what closes what a template engine fills in.
const PAIRS: [(&str, &str); 8] = [
    ("{{--", "--}}"),
    ("{{{", "}}}"),
    ("{{", "}}"),
    ("{!!", "!!}"),
    ("{%", "%}"),
    ("{#", "#}"),
    ("<%", "%>"),
    ("*|", "|*"),
];

/// What a template engine fills in, in one text.
///
/// What closes each is found once. A text that opens many and closes none is
/// otherwise searched to its end for every one of them.
struct Template<'t> {
    text: &'t str,
    /// Where each of [`PAIRS`] is last closed.
    last: [Option<usize>; 8],
    /// The `)` of each `(` that has one.
    brackets: BTreeMap<usize, usize>,
}

impl<'t> Template<'t> {
    fn new(text: &'t str) -> Self {
        let mut open = Vec::new();
        let mut brackets = BTreeMap::new();
        for (at, bracket) in text.match_indices(['(', ')']) {
            if bracket == "(" {
                open.push(at);
            } else {
                brackets.extend(open.pop().map(|open| (open, at)));
            }
        }
        Self {
            text,
            last: PAIRS.map(|(_, close)| text.rfind(close)),
            brackets,
        }
    }

    /// How long what a template engine fills in is, at the byte `at`.
    ///
    /// Blade's `@directive` counts where it starts a word, so `before` is the
    /// character before it, if there is one.
    fn at(&self, at: usize, before: Option<char>) -> Option<usize> {
        let rest = self.text.get(at..)?;
        let mut pairs = PAIRS.iter().zip(self.last);
        if let Some(((open, close), last)) = pairs.find(|((open, _), _)| rest.starts_with(open)) {
            let inside = rest.get(open.len()..)?;
            let end = last
                .filter(|last| (at + open.len()..).contains(last))
                .and_then(|_| inside.find(close))?;
            return Some(open.len() + end + close.len());
        }
        let name = rest.strip_prefix('@')?;
        if before.is_some_and(|before| !before.is_whitespace()) {
            return None;
        }
        let after = name.trim_start_matches(|char: char| char.is_ascii_alphabetic());
        let (word, _) = name.split_at_checked(name.len() - after.len())?;
        let known = DIRECTIVES.contains(&word);
        let arguments = after.trim_start_matches(' ');
        if arguments.starts_with('(') && (known || arguments.len() == after.len()) {
            let open = self.text.len() - arguments.len();
            return Some(self.brackets.get(&open)? + 1 - at);
        }
        known.then_some(1 + word.len())
    }
}

/// Blade's directives, which need no brackets after them to be read as one.
const DIRECTIVES: [&str; 40] = [
    "if",
    "elseif",
    "else",
    "endif",
    "unless",
    "endunless",
    "isset",
    "endisset",
    "empty",
    "endempty",
    "foreach",
    "endforeach",
    "forelse",
    "endforelse",
    "for",
    "endfor",
    "while",
    "endwhile",
    "switch",
    "case",
    "break",
    "default",
    "endswitch",
    "auth",
    "endauth",
    "guest",
    "endguest",
    "lang",
    "choice",
    "include",
    "component",
    "endcomponent",
    "slot",
    "endslot",
    "section",
    "endsection",
    "yield",
    "verbatim",
    "endverbatim",
    "csrf",
];
