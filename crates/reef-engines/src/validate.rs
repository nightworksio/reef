//! What is checked before a proposal becomes a translation (AGENTS.md,
//! rule 3).
//!
//! A proposal is held to the message it translates, as the payload describes
//! it: a text for each condition the target language needs, the plural
//! categories of that language, the placeholders and tags of the source, and
//! syntax that reads. Each problem is a check result, of the check `reef.toml`
//! sets its severity by, so a project that lets a locale warn of its plurals
//! has them warned of here too. What makes a text no text at all, such as an
//! empty one or a second one for the same condition, always fails.

use std::fmt;

use lunarlight_messageformat as mf;
use lunarlight_messageformat::placeholder::{self, MismatchKind, PlaceholderError, Style};
use lunarlight_secret::REDACTED;
use reef_config::{Check, Checks, Severity};
use reef_context::{Clean, Payload, PlaceholderKind, Text};
use reef_memory::{Abstracted, Slot, SlotKind};
use reef_model::{Syntax, Variant, When};

use crate::proposal::{Proposal, Said};

/// Something wrong with a proposal: a check result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The check of the gate it fails.
    pub check: Check,
    /// How serious it is, as `reef.toml` says for the locale.
    pub severity: Severity,
    /// The text it is in, by its condition, empty for one that always
    /// applies.
    pub when: String,
    /// What is wrong, naming no more than the message and the proposal hold.
    pub what: String,
}

impl Problem {
    /// Whether it keeps the proposal from becoming a translation.
    #[must_use]
    pub fn blocks(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.when.is_empty() {
            write!(f, "[{}] ", self.when)?;
        }
        write!(f, "{} ({})", self.what, self.check.name())
    }
}

/// A proposal that passed the checks: the only way to a text that may be
/// written into a catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    texts: Vec<Said>,
    engine: String,
    confidence: Option<u8>,
    note: Option<String>,
    warnings: Vec<Problem>,
}

impl Translation {
    /// A text for each condition the target language needs, in the order the
    /// message has them.
    #[must_use]
    pub fn texts(&self) -> &[Said] {
        &self.texts
    }

    /// The texts as the variants of a message.
    #[must_use]
    pub fn variants(&self) -> Vec<Variant> {
        let texts = self.texts.iter();
        texts
            .map(|said| Variant {
                when: conditions(&said.when),
                text: said.text.clone(),
            })
            .collect()
    }

    /// Who proposed it: an engine's id, or `tm-exact`.
    #[must_use]
    pub fn engine(&self) -> &str {
        &self.engine
    }

    /// How sure the engine was, from 0 to 100, where it said.
    #[must_use]
    pub fn confidence(&self) -> Option<u8> {
        self.confidence
    }

    /// What the engine said a reviewer should know.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// What the checks warned of, without failing it.
    #[must_use]
    pub fn warnings(&self) -> &[Problem] {
        &self.warnings
    }

    /// The same translation, warned of `more` as well: what a check outside
    /// these found, without failing it.
    #[must_use]
    pub(crate) fn warned(mut self, more: Vec<Problem>) -> Self {
        self.warnings.extend(more);
        self
    }
}

/// `proposal` as a translation of `payload`'s message, when nothing in it
/// fails the gate.
///
/// # Errors
///
/// Every problem found, warnings included, when one of them fails it.
pub fn accept(
    payload: &Payload,
    proposal: Proposal,
    checks: &Checks,
) -> Result<Translation, Vec<Problem>> {
    let problems = validate(payload, &proposal.texts, checks);
    if problems.iter().any(Problem::blocks) {
        return Err(problems);
    }
    Ok(translation(payload, proposal, problems))
}

/// `proposal`, which passed, with its texts in the order of the message.
pub(crate) fn translation(
    payload: &Payload,
    proposal: Proposal,
    warnings: Vec<Problem>,
) -> Translation {
    let texts = expected(payload).into_iter().filter_map(|when| {
        let given = proposal.texts.iter();
        given.into_iter().find(|said| said.when == when).cloned()
    });
    Translation {
        texts: texts.collect(),
        engine: proposal.engine,
        confidence: proposal.confidence,
        note: proposal.note,
        warnings,
    }
}

/// What is wrong with `texts` as a translation of `payload`'s message.
#[must_use]
pub fn validate(payload: &Payload, texts: &[Said], checks: &Checks) -> Vec<Problem> {
    let mut found = Found {
        payload,
        checks,
        problems: Vec::new(),
    };
    let expected = expected(payload);
    for when in &expected {
        let mut given = texts.iter().filter(|said| said.when == *when);
        match (given.next(), given.next()) {
            (None, _) => found.form(when, format!("there is no text for {}", named(when))),
            (Some(said), second) => {
                if second.is_some() {
                    found.always(when, "there is more than one text for it".to_owned());
                }
                found.text(when, &said.text);
            }
        }
    }
    for said in texts.iter().filter(|said| !expected.contains(&said.when)) {
        let what = format!("no text for {} is asked for", named(&said.when));
        found.form(&said.when, what);
    }
    found.problems
}

/// The conditions a translation needs a text for: the message's, with each
/// plural or ordinal category for those of the target language.
pub(crate) fn expected(payload: &Payload) -> Vec<String> {
    let source = &payload.message;
    let mut wanted: Vec<String> = Vec::new();
    for text in &source.texts {
        let mut combined = vec![String::new()];
        for part in when_of(text).split('&').filter(|part| !part.is_empty()) {
            let options: Vec<String> = match form(part) {
                Some(Form::Plural) => source.plurals.iter().map(|&c| c.to_owned()).collect(),
                Some(Form::Ordinal) => source
                    .ordinals
                    .iter()
                    .map(|c| format!("ordinal:{c}"))
                    .collect(),
                None => vec![part.to_owned()],
            };
            combined = combined
                .iter()
                .flat_map(|before| options.iter().map(move |option| joined(before, option)))
                .collect();
        }
        for when in combined {
            if !wanted.contains(&when) {
                wanted.push(when);
            }
        }
    }
    wanted
}

fn joined(before: &str, option: &str) -> String {
    if before.is_empty() {
        option.to_owned()
    } else {
        format!("{before}&{option}")
    }
}

fn when_of(text: &Text) -> &str {
    text.when.as_ref().map_or("", Clean::as_str)
}

/// Which kind of category a condition is, if it is one.
#[derive(Clone, Copy)]
enum Form {
    Plural,
    Ordinal,
}

fn form(part: &str) -> Option<Form> {
    let category = |name: &str| mf::Category::named(name).is_some();
    if category(part) {
        Some(Form::Plural)
    } else {
        part.strip_prefix("ordinal:")
            .filter(|name| category(name))
            .map(|_| Form::Ordinal)
    }
}

/// A condition, as a problem names it.
fn named(when: &str) -> String {
    if when.is_empty() {
        "the message".to_owned()
    } else {
        format!("`{when}`")
    }
}

/// The conditions of a variant, written as `reef-context` writes them.
pub(crate) fn written(when: &[When]) -> String {
    let end = |end: &Option<i64>| end.map_or_else(|| "*".to_owned(), |end| end.to_string());
    let parts: Vec<String> = when
        .iter()
        .map(|when| match when {
            When::Plural(category) => category.clone(),
            When::Ordinal(category) => format!("ordinal:{category}"),
            When::Count { from, to } if from.is_some() && from == to => format!("={}", end(from)),
            When::Count { from, to } => format!("{}..{}", end(from), end(to)),
            When::Is { what, value } => format!("{what}={value}"),
        })
        .collect();
    parts.join("&")
}

/// A condition as the conditions of a variant.
fn conditions(when: &str) -> Vec<When> {
    let parts = when.split('&').filter(|part| !part.is_empty());
    parts
        .map(|part| match (form(part), part.split_once('=')) {
            (Some(Form::Plural), _) => When::Plural(part.to_owned()),
            (Some(Form::Ordinal), _) => {
                When::Ordinal(part.trim_start_matches("ordinal:").to_owned())
            }
            (None, Some(("", count))) => {
                let count = count.parse().ok();
                When::Count {
                    from: count,
                    to: count,
                }
            }
            (None, Some((what, value))) => When::Is {
                what: what.to_owned(),
                value: value.to_owned(),
            },
            (None, None) => {
                let (from, to) = part.split_once("..").unwrap_or((part, part));
                When::Count {
                    from: from.parse().ok(),
                    to: to.parse().ok(),
                }
            }
        })
        .collect()
}

/// The source's text a translation's text for `when` is held to: the one for
/// the same condition, or else the one for `other`, or else the first.
fn source_of<'p>(payload: &'p Payload, when: &str) -> &'p str {
    let texts = &payload.message.texts;
    let other: Vec<&str> = when
        .split('&')
        .map(|part| match form(part) {
            Some(Form::Plural) => "other",
            Some(Form::Ordinal) => "ordinal:other",
            None => part,
        })
        .collect();
    let other = other.join("&");
    let found = texts.iter().find(|text| when_of(text) == when);
    let found = found.or_else(|| texts.iter().find(|text| when_of(text) == other));
    found
        .or(texts.first())
        .map_or("", |text| text.text.as_str())
}

/// The problems found so far.
struct Found<'a> {
    payload: &'a Payload,
    checks: &'a Checks,
    problems: Vec<Problem>,
}

impl Found<'_> {
    /// A problem of `check`, as serious as `reef.toml` makes it.
    fn add(&mut self, check: Check, when: &str, what: String) {
        let severity = self.checks.severity(check, &self.payload.into);
        if severity != Severity::Off {
            self.problems.push(Problem {
                check,
                severity,
                when: when.to_owned(),
                what,
            });
        }
    }

    /// A problem that leaves no text to speak of, which no setting excuses.
    fn always(&mut self, when: &str, what: String) {
        self.problems.push(Problem {
            check: Check::Missing,
            severity: Severity::Error,
            when: when.to_owned(),
            what,
        });
    }

    /// A text that is missing or not asked for, by what its condition is.
    fn form(&mut self, when: &str, what: String) {
        if when.split('&').any(|part| form(part).is_some()) {
            self.add(Check::Plurals, when, what);
        } else {
            self.always(when, what);
        }
    }

    fn text(&mut self, when: &str, text: &str) {
        let source = source_of(self.payload, when);
        if text.trim().is_empty() && !source.trim().is_empty() {
            self.always(when, "the text is empty".to_owned());
            return;
        }
        let marker = REDACTED.trim_end_matches(']');
        if text.contains(marker) && !source.contains(marker) {
            let what = "the text holds a redaction marker, where something was taken out";
            self.add(Check::Placeholders, when, what.to_owned());
        }
        match self.payload.message.syntax {
            Syntax::Plain => self.plain(when, source, text),
            Syntax::Icu => self.parsed(when, source, text, mf::Syntax::One),
            Syntax::Mf2 => self.parsed(when, source, text, mf::Syntax::Two),
        }
        if let Some(most) = self.payload.max_length {
            let length = text.chars().count();
            if length > usize::try_from(most).unwrap_or(usize::MAX) {
                let what = format!("the text has {length} characters, more than the {most} it may");
                self.add(Check::Length, when, what);
            }
        }
    }

    /// The placeholders of `source` and of `text` as the message's format
    /// writes them. None of either where the format does not say, and where
    /// its source is not written that way: both are then scanned alone.
    ///
    /// # Errors
    ///
    /// Where the source reads and `text` does not.
    fn read(&self, source: &str, text: &str) -> Result<(Read, Read), PlaceholderError> {
        let Some((style, asked)) = self
            .payload
            .message
            .writes
            .and_then(|style| Some((style, style.find(source).ok()?)))
        else {
            return Ok(Default::default());
        };
        // An app formats a string only when it has a value for it. Without
        // one a `%` is a percent sign, also in `50 % de`, where a string that
        // is formatted has a conversion.
        if asked.is_empty() && matches!(style, Style::AndroidText | Style::Apple) {
            return Ok(Default::default());
        }
        Ok((asked, style.find(text)?))
    }

    /// The placeholders of `text`, `given`, held to those of `source`,
    /// `asked`: what each refers to and what it is taken as, however it is
    /// written and however often. One of another text of the message, such as
    /// the count its `one` leaves out, is known to the app as well.
    fn compared(
        &mut self,
        when: &str,
        source: &str,
        text: &str,
        asked: &[placeholder::Placeholder],
        given: &[placeholder::Placeholder],
    ) {
        let message = &self.payload.message;
        let known: Read = message
            .texts
            .iter()
            .filter_map(|text| message.writes?.find(text.text.as_str()).ok())
            .flatten()
            .collect();
        let strange = placeholder::compare(&known, given);
        for mismatch in placeholder::compare(asked, given) {
            let (of, what) = match mismatch.kind {
                MismatchKind::Missing => (source, "is missing"),
                MismatchKind::Unknown if strange.contains(&mismatch) => {
                    (text, "is no placeholder of the message")
                }
                MismatchKind::OtherConversion => {
                    (text, "takes its value as another kind than in the message")
                }
                _ => continue,
            };
            let written = of.get(mismatch.span).unwrap_or_default();
            self.add(Check::Placeholders, when, format!("`{written}` {what}"));
        }
    }

    /// A plain text, held to its source by its placeholders and tags.
    fn plain(&mut self, when: &str, source: &str, text: &str) {
        let (asked, given) = self.read(source, text).unwrap_or_else(|error| {
            let what = format!("a placeholder of the text does not read: {error}");
            self.add(Check::Syntax, when, what);
            Default::default()
        });
        self.compared(when, source, text, &asked, &given);
        let given = Scanned::beside(text, &given);
        let asked = Scanned::beside(source, &asked);
        let placeholders = &self.payload.message.placeholders;
        let known: Vec<&str> = placeholders
            .iter()
            .filter(|placeholder| placeholder.kind == PlaceholderKind::Value)
            .map(|placeholder| placeholder.written.as_str())
            .collect();
        let (has, needs) = (given.values(), asked.values());
        for value in has.iter().filter(|value| !known.contains(&value.as_str())) {
            let what = format!("`{value}` is no placeholder of the message");
            self.add(Check::Placeholders, when, what);
        }
        for value in needs.iter().filter(|value| !has.contains(value)) {
            self.add(Check::Placeholders, when, format!("`{value}` is missing"));
        }
        let (has, needs) = (given.in_turn(), asked.in_turn());
        let (more, less) = (without(has.clone(), &needs), without(needs.clone(), &has));
        // One the message has not at all was named above, and so was one that
        // is gone altogether.
        for value in more.iter().filter(|value| needs.contains(value)) {
            let what = format!("`{value}` is there more often than in the message");
            self.add(Check::Placeholders, when, what);
        }
        for value in less.iter().filter(|value| has.contains(value)) {
            let what = format!("`{value}` is there less often than in the message");
            self.add(Check::Placeholders, when, what);
        }
        if more.is_empty() && less.is_empty() && has != needs {
            let what = format!(
                "`{}` are in another order than the message's `{}`, and each takes the value of its place",
                has.join("`, `"),
                needs.join("`, `")
            );
            self.add(Check::Placeholders, when, what);
        }
        let (has, needs) = (given.tags(), asked.tags());
        for tag in without(needs.clone(), &has) {
            self.add(Check::Markup, when, format!("`{tag}` is missing"));
        }
        for tag in without(has, &needs) {
            self.add(
                Check::Markup,
                when,
                format!("`{tag}` is not in the message"),
            );
        }
    }

    /// A text of ICU `MessageFormat` or `MessageFormat` 2: it reads, it has
    /// the plural categories of the language, and the arguments and markup of
    /// its source.
    fn parsed(&mut self, when: &str, source: &str, text: &str, syntax: mf::Syntax) {
        let name = match syntax {
            mf::Syntax::One => "ICU MessageFormat",
            mf::Syntax::Two => "MessageFormat 2",
        };
        let message = match mf::Message::parse(text, syntax) {
            Ok(message) => message,
            Err(errors) => {
                for error in errors {
                    self.add(
                        Check::Syntax,
                        when,
                        format!("the text is no {name}: {error}"),
                    );
                }
                return;
            }
        };
        let mut findings = message.check(&self.payload.into);
        if let Ok(source) = mf::Message::parse(source, syntax) {
            findings.extend(message.compare(&source));
        }
        for finding in findings {
            let (check, said) = described(finding.kind);
            self.add(check, when, format!("{said}: `{}`", finding.name));
        }
    }
}

/// The check a finding of `lunarlight-messageformat` fails, and what it says.
/// One of a kind that is not listed is still a finding: it fails the check
/// of the syntax, under its own name.
fn described(kind: mf::FindingKind) -> (Check, &'static str) {
    let listed = FINDINGS.iter().find(|(listed, ..)| *listed == kind);
    listed.map_or((Check::Syntax, kind.name()), |(_, check, said)| {
        (*check, *said)
    })
}

/// Each kind of finding, the check it fails, and what it says.
const FINDINGS: &[(mf::FindingKind, Check, &str)] = &[
    (
        mf::FindingKind::MissingCategory,
        Check::Plurals,
        "the language has this category, and there is no variant for it",
    ),
    (
        mf::FindingKind::UnusedCategory,
        Check::Plurals,
        "the language has no such category, so the variant is never shown",
    ),
    (
        mf::FindingKind::BadVariantKey,
        Check::Plurals,
        "the variant is for neither a number nor a category",
    ),
    (
        mf::FindingKind::UnpairedMarkup,
        Check::Markup,
        "the markup is not closed, or closes nothing",
    ),
    (
        mf::FindingKind::MissingArgument,
        Check::Placeholders,
        "the source's argument is missing",
    ),
    (
        mf::FindingKind::UnknownArgument,
        Check::Placeholders,
        "the source has no such argument",
    ),
    (
        mf::FindingKind::OtherArgumentKind,
        Check::Placeholders,
        "the argument is taken for something else than in the source",
    ),
    (
        mf::FindingKind::MissingMarkup,
        Check::Markup,
        "the source's markup is missing",
    ),
    (
        mf::FindingKind::UnknownMarkup,
        Check::Markup,
        "the source has no such markup",
    ),
];

/// The placeholders of a text, as the format of its message writes them.
type Read = Vec<placeholder::Placeholder>;

/// What a scan finds in a plain text beside the placeholders its format
/// writes: tags, and what another format would write.
struct Scanned<'a> {
    text: Abstracted,
    read: &'a [placeholder::Placeholder],
}

impl<'a> Scanned<'a> {
    fn beside(text: &str, read: &'a [placeholder::Placeholder]) -> Self {
        Self {
            text: Abstracted::of(text, Syntax::Plain),
            read,
        }
    }

    /// Its placeholders, but those that were read.
    fn placeholders(&self) -> impl Iterator<Item = &str> {
        let slots = self.text.slots().iter().enumerate();
        slots
            .filter(|(_, slot)| slot.kind == SlotKind::Placeholder)
            .filter(|(_, Slot { range, .. })| {
                let apart = |read: &placeholder::Placeholder| {
                    read.span.end <= range.start || range.end <= read.span.start
                };
                self.read.iter().all(apart)
            })
            .map(|(index, _)| self.text.written(index))
    }

    /// Its placeholders, each once.
    fn values(&self) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for written in self.placeholders() {
            if !found.iter().any(|known| known == written) {
                found.push(written.to_owned());
            }
        }
        found
    }

    /// The `printf` conversions that take their value by their place, such as
    /// `%s`, in order and as often as it has each. One with a number or a
    /// name, such as `%1$s`, says which value it takes, so it may be moved and
    /// repeated.
    fn in_turn(&self) -> Vec<String> {
        self.placeholders()
            .filter(|written| written.starts_with('%') && !written.contains(['(', '$']))
            .map(str::to_owned)
            .collect()
    }

    /// Its tags, as often as it has each.
    fn tags(&self) -> Vec<String> {
        let slots = self.text.slots().iter().enumerate();
        slots
            .filter(|(_, slot)| {
                matches!(
                    slot.kind,
                    SlotKind::Open | SlotKind::Close | SlotKind::Standalone
                )
            })
            .map(|(index, _)| self.text.written(index).to_owned())
            .collect()
    }
}

/// `from`, with one of each of `taken` taken out.
fn without(mut from: Vec<String>, taken: &[String]) -> Vec<String> {
    for tag in taken {
        if let Some(at) = from.iter().position(|kept| kept == tag) {
            from.remove(at);
        }
    }
    from
}
