//! A payload, written out for each kind of engine.
//!
//! - [`text`]: for a language model's prompt, as plain text with labels.
//! - [`json`]: for a language model that is given structured input, as the
//!   payload's JSON, compact and in the order of its fields.
//! - [`mt`]: for a translation API, the texts and what its parameters take.
//!
//! Each is made of the payload's [`Clean`] texts and Reef's own words, and
//! the same payload always gives the same bytes.

use std::fmt::Write;

use reef_memory::Formality;

use crate::clean::{Clean, Rendered};
use crate::payload::{FormKind, Payload, PlaceholderKind, Style, Text, formality_name};

/// What a translation API is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Mt {
    /// The texts to translate, one per variant, in the message's order.
    pub texts: Vec<Clean>,
    /// Text about the message that is not translated, for an API that takes
    /// it, such as `DeepL`'s `context`.
    pub context: Option<Rendered>,
    /// Each term and the translation it must have.
    pub glossary: Vec<(Clean, Clean)>,
    /// How formally to address the reader, where the style guide says.
    pub formality: Option<Formality>,
}

/// `payload` as the JSON its types serialise to.
#[must_use]
pub fn json(payload: &Payload) -> Rendered {
    // Strings, numbers and lists of them always serialise.
    Rendered::of(serde_json::to_string(payload).unwrap_or_default())
}

/// `payload` for a translation API.
#[must_use]
pub fn mt(payload: &Payload) -> Mt {
    let mut context: Vec<&str> = Vec::new();
    context.extend(payload.description.as_ref().map(Clean::as_str));
    let key = payload.key.as_ref().map(|key| format!("Key: {key}"));
    context.extend(key.as_deref());
    context.extend(payload.neighbours.iter().map(|other| other.source.as_str()));
    let glossary = payload.glossary.iter().filter_map(|term| {
        let required = term.required.as_ref();
        let required = required.or_else(|| term.keep.then_some(&term.source))?;
        Some((term.source.clone(), required.clone()))
    });
    let formality = payload.style.as_ref().map(|style| style.formality);
    Mt {
        texts: payload
            .message
            .texts
            .iter()
            .map(|text| text.text.clone())
            .collect(),
        context: (!context.is_empty()).then(|| Rendered::of(context.join("\n"))),
        glossary: glossary.collect(),
        formality: formality.filter(|formality| *formality != Formality::Any),
    }
}

/// `payload` as plain text, for a language model.
#[must_use]
pub fn text(payload: &Payload) -> Rendered {
    let mut out = Out(String::new());
    let message = &payload.message;
    out.line(
        0,
        &format!("Translate from {} into {}.", payload.from, payload.into),
    );
    out.blank();
    let syntax = match message.syntax {
        reef_model::Syntax::Plain => "plain text",
        reef_model::Syntax::Icu => "ICU MessageFormat",
        reef_model::Syntax::Mf2 => "MessageFormat 2",
    };
    out.line(0, &format!("Message, in {syntax}:"));
    out.texts(&message.texts);
    if !message.placeholders.is_empty() {
        out.line(0, "Keep each of these exactly as it is written:");
        for placeholder in &message.placeholders {
            let what = match placeholder.kind {
                PlaceholderKind::Value => "a value the app fills in",
                PlaceholderKind::Tag => "markup",
            };
            let takes = if placeholder.takes.is_empty() {
                String::new()
            } else {
                format!(", a {}", placeholder.takes.join(" or "))
            };
            out.line(1, &format!("{}: {what}{takes}", placeholder.written));
        }
    }
    for (name, categories) in [("plural", &message.plurals), ("ordinal", &message.ordinals)] {
        if !categories.is_empty() {
            let categories = categories.join(", ");
            out.line(
                0,
                &format!("The translation needs a text for each {name} category: {categories}."),
            );
        }
    }
    about(&mut out, payload);
    Rendered::of(out.0)
}

/// Level 1 and up.
fn about(out: &mut Out, payload: &Payload) {
    let mut facts: Vec<(&str, String)> = Vec::new();
    let mut fact = |label, value: Option<String>| facts.extend(value.map(|value| (label, value)));
    fact("Key", payload.key.as_ref().map(ToString::to_string));
    fact("File", payload.file.as_ref().map(ToString::to_string));
    fact(
        "Description",
        payload.description.as_ref().map(ToString::to_string),
    );
    fact(
        "Length",
        payload
            .max_length
            .map(|most| format!("at most {most} characters")),
    );
    if !facts.is_empty() {
        out.blank();
        for (label, value) in facts {
            out.line(0, &format!("{label}: {value}"));
        }
    }
    if !payload.forms.is_empty() {
        out.section("What the message chooses by:");
        for form in &payload.forms {
            let by = match form.by {
                FormKind::Plural => "plural category",
                FormKind::Ordinal => "ordinal category",
                FormKind::Count => "count",
                FormKind::Select => "value",
            };
            let argument = form
                .argument
                .as_ref()
                .map_or_else(String::new, |argument| format!("{argument}, "));
            out.line(1, &format!("{argument}by {by}: {}", joined(&form.values)));
        }
    }
    glossary(out, payload);
    if let Some(style) = &payload.style {
        guided(out, style);
    }
    if !payload.memory.is_empty() {
        out.section("Earlier translations of texts like it:");
        for remembered in &payload.memory {
            out.line(1, &format!("{}% alike:", remembered.score));
            out.texts_at(2, &remembered.source);
            out.line(2, "translated as:");
            out.texts_at(2, &remembered.translation);
        }
    }
    code(out, payload);
}

/// The glossary's terms, and what each is to be written as.
fn glossary(out: &mut Out, payload: &Payload) {
    if payload.glossary.is_empty() {
        return;
    }
    out.section("Glossary:");
    for term in &payload.glossary {
        let mut said: Vec<String> = Vec::new();
        if let Some(required) = &term.required {
            said.push(format!("write \"{required}\""));
        } else if term.keep {
            said.push("keep it as it is".to_owned());
        }
        if !term.forbidden.is_empty() {
            let words: Vec<String> = term.forbidden.iter().map(|w| format!("\"{w}\"")).collect();
            said.push(format!("never {}", words.join(" or ")));
        }
        let notes: Vec<&Clean> = term.note.iter().chain(&term.locale_note).collect();
        out.line(
            1,
            &format!("\"{}\": {}{}", term.source, said.join(", "), noted(&notes)),
        );
    }
}

/// The style the translation is written in.
fn guided(out: &mut Out, style: &Style) {
    out.blank();
    out.line(
        0,
        &format!("Formality: {}", formality_name(style.formality)),
    );
    if let Some(tone) = &style.tone {
        out.line(0, &format!("Tone: {tone}"));
    }
    if !style.rules.is_empty() {
        out.line(0, "Rules:");
        for rule in &style.rules {
            let prefer = rule
                .prefer
                .as_ref()
                .map_or_else(String::new, |prefer| format!(", prefer {prefer}"));
            let notes: Vec<&Clean> = rule.note.iter().collect();
            out.line(
                1,
                &format!("avoid \"{}\"{prefer}{}", rule.avoid, noted(&notes)),
            );
        }
    }
    if let Some(guidance) = &style.guidance {
        out.line(0, "Style guide:");
        out.line(1, guidance.as_str());
    }
}

/// Level 2 and up.
fn code(out: &mut Out, payload: &Payload) {
    if !payload.usages.is_empty() {
        out.section("Where the code uses it:");
        for place in &payload.usages {
            let mut said = format!("{}:{}, by {}", place.file, place.line, place.call);
            if let Some(component) = &place.component {
                let _ = write!(said, ", in {component}");
            }
            if !place.variables.is_empty() {
                let _ = write!(said, ", passing {}", joined(&place.variables));
            }
            out.line(1, &said);
            if let Some(snippet) = &place.snippet {
                let lines: Vec<&str> = snippet.code.as_str().split('\n').collect();
                let numbers = (snippet.from..).take(lines.len());
                let width = numbers.last().map_or(1, |last| last.to_string().len());
                for (number, line) in (snippet.from..).zip(lines) {
                    out.line(2, &format!("{number:>width$} | {line}"));
                }
            }
        }
    }
    if !payload.neighbours.is_empty() {
        out.section("Messages beside it:");
        for other in &payload.neighbours {
            let translation = other
                .translation
                .as_ref()
                .map_or_else(String::new, |text| format!(", translated \"{text}\""));
            out.line(
                1,
                &format!("{}: \"{}\"{translation}", other.key, other.source),
            );
        }
    }
    if let Some(shot) = &payload.screenshot {
        out.blank();
        out.line(
            0,
            &format!("Screenshot: {} ({})", shot.digest, shot.media_type),
        );
    }
}

/// Notes, in brackets after what they are about.
fn noted(notes: &[&Clean]) -> String {
    if notes.is_empty() {
        return String::new();
    }
    let notes: Vec<&str> = notes.iter().map(|note| note.as_str()).collect();
    format!(" ({})", notes.join(" "))
}

/// Texts with commas between them.
fn joined(texts: &[Clean]) -> String {
    let texts: Vec<&str> = texts.iter().map(Clean::as_str).collect();
    texts.join(", ")
}

/// Text being written, two spaces to a step of indentation.
struct Out(String);

impl Out {
    /// `text` at `depth`, each of its lines indented alike.
    fn line(&mut self, depth: usize, text: &str) {
        let indent = "  ".repeat(depth);
        for line in text.split('\n') {
            self.0.push_str(&indent);
            self.0.push_str(line);
            self.0.push('\n');
        }
    }

    fn blank(&mut self) {
        self.0.push('\n');
    }

    /// A blank line, and a heading.
    fn section(&mut self, heading: &str) {
        self.blank();
        self.line(0, heading);
    }

    fn texts(&mut self, texts: &[Text]) {
        self.texts_at(1, texts);
    }

    /// Each text, after its conditions where it has them.
    fn texts_at(&mut self, depth: usize, texts: &[Text]) {
        for text in texts {
            match &text.when {
                Some(when) => self.line(depth, &format!("[{when}] {}", text.text)),
                None => self.line(depth, text.text.as_str()),
            }
        }
    }
}
