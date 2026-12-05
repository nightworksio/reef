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
//! not read: Reef has no reader for HTML that keeps every byte yet.

mod mjml;
mod plain;

use reef_model::{Catalog, Locale};

use crate::document::{self, Document};
use crate::{Change, Error, File, Format};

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

    fn write(&self, file: &File<'_>, changes: &[Change]) -> Result<String, Error> {
        document::write(kind(file), file, changes)
    }

    fn start(&self, source: &File<'_>, _: &Locale) -> String {
        source.text.to_owned()
    }
}

/// How long what a template engine fills in is, at the start of `rest`.
///
/// Blade's `@directive` counts where it starts a word, so `before` is the
/// character before it, if there is one.
pub(crate) fn template(rest: &str, before: Option<char>) -> Option<usize> {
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
    if let Some((open, close)) = PAIRS.iter().find(|(open, _)| rest.starts_with(open)) {
        let end = rest.get(open.len()..)?.find(close)?;
        return Some(open.len() + end + close.len());
    }
    let name = rest.strip_prefix('@')?;
    if before.is_some_and(|before| !before.is_whitespace()) {
        return None;
    }
    let length = name
        .find(|char: char| !char.is_ascii_alphabetic())
        .unwrap_or(name.len());
    let (word, after) = name.split_at(length);
    let known = DIRECTIVES.contains(&word);
    let spaces = after.len() - after.trim_start_matches(' ').len();
    let arguments = match after.trim_start_matches(' ') {
        brackets if brackets.starts_with('(') && (known || spaces == 0) => brackets,
        _ => return (known && length > 0).then_some(1 + length),
    };
    let mut depth = 0_usize;
    for (at, char) in arguments.char_indices() {
        match char {
            '(' => depth += 1,
            ')' if depth == 1 => return Some(1 + length + spaces + at + 1),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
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
