//! What an engine is given: engine-neutral, structured, and redacted.
//!
//! Every text in these types is a [`Clean`]; besides those they hold numbers,
//! locales, and words of Reef's own. Each type is `#[non_exhaustive]`, so only
//! [`assemble`](crate::assemble) builds one.

use lunarlight_crypto::Digest;
use lunarlight_messageformat::placeholder;
use reef_config::PerRequest;
use reef_memory::Formality;
use reef_model::{ContextLevel, Locale, Syntax};
use serde::{Serialize, Serializer};

use crate::clean::{Clean, Redactions};
use crate::render;

/// A message to translate, and what an engine is told about it.
///
/// Its JSON form is [`render::json`]. A field with nothing in it is left
/// out of that, so a payload of level 0 is the message alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Payload {
    /// The level it was assembled at.
    #[serde(serialize_with = "written")]
    pub level: ContextLevel,
    /// The language translated from.
    #[serde(serialize_with = "tag")]
    pub from: Locale,
    /// The language translated into.
    #[serde(serialize_with = "tag")]
    pub into: Locale,
    /// The message. It is never dropped.
    pub message: Source,
    /// Its key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<Clean>,
    /// The catalog it is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<Clean>,
    /// What the catalog tells translators about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Clean>,
    /// The most characters a translation may have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    /// What its plurals and selects choose by.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<Form>,
    /// The glossary's terms in it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub glossary: Vec<Term>,
    /// How a translation into the language should read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<Style>,
    /// Earlier translations of texts like it, best first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<Remembered>,
    /// Where the code uses it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub usages: Vec<Place>,
    /// The messages beside it, nearest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub neighbours: Vec<Neighbour>,
    /// Where it is shown, at level 3.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<Shot>,
    /// How it fits the request's budget. Not sent.
    #[serde(skip)]
    pub fit: Fit,
    /// What the redactor removed. Not sent.
    #[serde(skip)]
    pub redactions: Redactions,
}

impl Payload {
    /// A hash of what is sent, in hexadecimal, for the engine's cache: the
    /// same message, context and plan give the same hash.
    #[must_use]
    pub fn hash(&self) -> String {
        Digest::of(render::json(self).as_str()).hex()
    }
}

/// The message to translate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Source {
    /// How its texts are written.
    #[serde(serialize_with = "written")]
    pub syntax: Syntax,
    /// How it writes its placeholders, where its format says. Not sent: what
    /// they are is in `placeholders`.
    #[serde(skip)]
    pub writes: Option<placeholder::Style>,
    /// Its texts, in the catalog's order. A translation has one for each.
    pub texts: Vec<Text>,
    /// What in the texts is kept exactly as it is written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placeholders: Vec<Placeholder>,
    /// The plural categories the target language needs, where the message
    /// has plurals.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plurals: Vec<&'static str>,
    /// The ordinal categories the target language needs, where the message
    /// has ordinals.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ordinals: Vec<&'static str>,
}

/// One text of a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Text {
    /// When it is the one shown, as `one`, `ordinal:few`, `=0`, `2..*` or
    /// `device=mac`, with `&` between several. Nothing when it always is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<Clean>,
    /// The text.
    pub text: Clean,
}

/// Something in a text that the translation keeps as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Placeholder {
    /// As it is written: `:name`, `{count}`, `<b>`. In ICU and
    /// `MessageFormat` 2, the name of the argument.
    pub written: Clean,
    /// What it is.
    pub kind: PlaceholderKind,
    /// What the app gives it, where the message says: `text`, `number`,
    /// `date_time`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub takes: Vec<&'static str>,
}

/// What a placeholder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlaceholderKind {
    /// A value the app fills in.
    Value,
    /// Markup: a tag that opens, closes or stands alone.
    Tag,
}

/// What a plural or a select of the message chooses by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Form {
    /// The argument it looks at, where the message names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub argument: Option<Clean>,
    /// How it chooses.
    pub by: FormKind,
    /// What it has a text for, in the message's order.
    pub values: Vec<Clean>,
}

/// How a form chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FormKind {
    /// By the plural category of a count.
    Plural,
    /// By the ordinal category of a position.
    Ordinal,
    /// By ranges of a count.
    Count,
    /// By a value, such as a gender.
    Select,
}

/// A glossary term found in the message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Term {
    /// The term, as the source writes it.
    pub source: Clean,
    /// The translation the text must have.
    #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
    pub required: Option<Clean>,
    /// Whether it stays as it is where the language has no `use` for it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep: bool,
    /// Translations the text must not have.
    #[serde(rename = "forbid", skip_serializing_if = "Vec::is_empty")]
    pub forbidden: Vec<Clean>,
    /// What the term means.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<Clean>,
    /// What a translator into the language should know of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale_note: Option<Clean>,
}

/// How a translation into the language should read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Style {
    /// How the reader is addressed.
    #[serde(serialize_with = "written")]
    pub formality: Formality,
    /// The tone, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Clean>,
    /// What to write and what not.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    /// The guide's free text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guidance: Option<Clean>,
}

/// Something to write, or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Rule {
    /// What a translation should not have.
    pub avoid: Clean,
    /// What to write instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefer: Option<Clean>,
    /// Why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<Clean>,
}

/// An earlier translation of a text like the message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Remembered {
    /// How alike the two sources are, from 0 to 100.
    pub score: u8,
    /// The source that was translated.
    pub source: Vec<Text>,
    /// Its translation, with the message's placeholders put in.
    pub translation: Vec<Text>,
}

/// A place in the code that uses the message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Place {
    /// The file, from the project's root.
    pub file: Clean,
    /// The line, counted from one.
    pub line: u32,
    /// What is called, such as `__` or `$t`.
    pub call: Clean,
    /// The component, screen or function the call is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<Clean>,
    /// The names of the variables it passes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Clean>,
    /// The code around it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<Snippet>,
}

/// Lines of code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Snippet {
    /// The number of its first line.
    pub from: u32,
    /// The lines, with a line break between each two. They are cut from
    /// the file after all of it was redacted, so a credential that begins
    /// before them or ends after them is found. Lines it took up are empty,
    /// so each line keeps its number.
    pub code: Clean,
}

/// A message beside the one to translate: in the same view, or near it in
/// the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Neighbour {
    /// Its key.
    pub key: Clean,
    /// Its first text in the source language.
    pub source: Clean,
    /// Its first text in the target language, where it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<Clean>,
}

/// A screenshot of the message, by where it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Shot {
    /// The hash it is kept under.
    pub digest: Clean,
    /// What kind of image it is.
    pub media_type: Clean,
    /// Its bytes, only where the project says an engine is sent them: no
    /// redactor reads a picture. The digest stands for them in the hash.
    #[serde(skip)]
    pub bytes: Option<Picture>,
}

/// The bytes of a screenshot. A page may show what a log should not, so its
/// `Debug` says how many there are alone.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture(pub(crate) std::sync::Arc<[u8]>);

impl Picture {
    /// The bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({} bytes)", self.0.len())
    }
}

/// How a payload fits the request's budget.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Fit {
    /// What it costs, in the unit of `request`.
    pub size: u32,
    /// What one request may carry.
    pub request: PerRequest,
    /// What was dropped to fit, in the order it was.
    pub dropped: Vec<Part>,
}

impl Fit {
    /// Whether it is larger than a request may be, even with everything
    /// dropped that may be.
    #[must_use]
    pub fn over(&self) -> bool {
        self.size > budget(self.request)
    }
}

/// The most a request may cost, in its own unit.
pub(crate) fn budget(request: PerRequest) -> u32 {
    match request {
        PerRequest::Tokens(most) | PerRequest::Chars(most) => most,
    }
}

/// A piece of context that is dropped when a payload is over its budget,
/// lowest value first. The message, its placeholders and forms, the key, the
/// description, the length, the glossary and the formality are never dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// A message beside it, the farthest first.
    Neighbour,
    /// The code around a usage, the last usage's first. The usage stays.
    Snippet,
    /// The style guide's free text.
    Guidance,
    /// A suggestion from the memory, the lowest score first.
    Suggestion,
    /// A rule of the style guide, the last first.
    Rule,
    /// A usage, the last first.
    Usage,
    /// The tone of the style guide.
    Tone,
    /// The catalog's file.
    File,
}

/// A type of another crate, written as the payload writes it.
trait Written: Copy {
    fn write<S: Serializer>(self, serializer: S) -> Result<S::Ok, S::Error>;
}

fn written<T: Written, S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
    value.write(serializer)
}

/// As its number.
impl Written for ContextLevel {
    fn write<S: Serializer>(self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(match self {
            Self::Text => 0,
            Self::Memory => 1,
            Self::Code => 2,
            Self::Screenshots => 3,
        })
    }
}

/// As `reef.toml` names it.
impl Written for Syntax {
    fn write<S: Serializer>(self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Self::Plain => "plain",
            Self::Icu => "icu",
            Self::Mf2 => "mf2",
        })
    }
}

/// As a style guide names it.
impl Written for Formality {
    fn write<S: Serializer>(self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(formality_name(self))
    }
}

fn tag<S: Serializer>(locale: &Locale, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(locale)
}

/// How a formality is written.
pub(crate) fn formality_name(formality: Formality) -> &'static str {
    match formality {
        Formality::Any => "any",
        Formality::Formal => "formal",
        Formality::Informal => "informal",
    }
}
