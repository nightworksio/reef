//! What a translation of a message is held to, text by text.
//!
//! A translation is held to the message it translates: a text for each
//! condition the language needs, the plural categories of that language, the
//! placeholders and tags of the source, syntax that reads, and the length its
//! place takes. Each problem is a check result, of the check `reef.toml` sets
//! its severity by.
//!
//! A count is a condition a person may choose: Laravel and ICU let a
//! language split its counts otherwise than its source, as Polish needs
//! `{1}`, `[2,4]` and `[5,*]` where English has `{1}` and `[2,*]`. So where a
//! catalog's translation has counts of its own, [`validate_written`] asks for
//! none of the source's and takes each of its own, held to the source text of
//! its condition. Where they cover every number from 1, no category is asked
//! for beside them; where they do not, one it lacks is still said. An engine is
//! asked for the source's conditions, so [`validate`] takes no other.
//!
//! A language with one form for every count, such as Turkish, needs no
//! plurals: where the library that shows a catalog shows a text without
//! conditions for any count, such a one is all of the translation.
//!
//! A text for one number alone may leave the count out: "a payment" for `one`
//! says it, in a language whose `one` is no other number. Where the text has a
//! placeholder the message has not, that may be the count, and it is missed.
//!
//! A text that is absent or empty, for a condition that is no plural, is
//! always an error of `missing`: a caller that reads a catalog rather than an
//! engine's answer may hold it to `missing` as `reef.toml` sets it, and
//! nothing else is. A second text for a condition, or one for a condition the
//! translation is not asked for, fails `plurals` where the condition is a
//! plural or ordinal category and `syntax` where it is not: which text the
//! app shows for it is not known. Every text given is held to the source
//! text of its condition, such a one too, so that what it says is checked
//! whatever is wrong with where it stands.

use lunarlight_messageformat as mf;
use lunarlight_messageformat::placeholder::{
    self, Mismatch, MismatchKind, Placeholder, PlaceholderError, Style,
};
use lunarlight_secret::REDACTED;
use reef_config::{Check, Checks, Severity};
use reef_formats::{Counted, FaultKind, Limit};
use reef_memory::{Abstracted, Slot, SlotKind};
use reef_model::{Syntax, When};

use crate::links;
use crate::original::{Original, Said};
use crate::problem::Problem;
use crate::when::{Form, conditions, form, named, only};

/// What is wrong with `texts` as a translation of `original` that Reef asked
/// for, as of an engine: a text for each condition asked for and no other,
/// as serious as `checks` makes each for the language translated into.
#[must_use]
pub fn validate(original: &Original, texts: &[Said], checks: &Checks) -> Vec<Problem> {
    validated(original, texts, checks, false)
}

/// What is wrong with `texts` as a translation of `original` that a person
/// wrote, in a catalog: as [`validate`] says, but where the texts have counts
/// of their own, the source's counts are not asked for and theirs are taken.
#[must_use]
pub fn validate_written(original: &Original, texts: &[Said], checks: &Checks) -> Vec<Problem> {
    validated(original, texts, checks, true)
}

/// Whether `when` is a count alone: `=1`, `2..4` or `5..*`.
fn counted(when: &str) -> bool {
    let all = conditions(when);
    !all.is_empty()
        && all
            .iter()
            .all(|when| matches!(when, When::Count { from, to } if from.is_some() || to.is_some()))
}

/// Whether the counts of `texts` that stand alone cover every whole number
/// from 1. Laravel shows for a 0 that none is for the text it would by place.
fn cover_all(texts: &[Said]) -> bool {
    let mut ranges: Vec<(i64, Option<i64>)> = texts
        .iter()
        .filter_map(|said| match conditions(&said.when).as_slice() {
            [When::Count { from, to }] => Some((from.unwrap_or(0), *to)),
            _ => None,
        })
        .collect();
    ranges.sort_unstable();
    // The first number that is not covered yet, until none is left.
    let mut next = 1_i64;
    for (from, to) in ranges {
        if from > next {
            return false;
        }
        let Some(to) = to else { return true };
        next = next.max(to.saturating_add(1));
    }
    false
}

/// What [`validate`] and [`validate_written`] say, the latter where
/// `written`.
fn validated(original: &Original, texts: &[Said], checks: &Checks, written: bool) -> Vec<Problem> {
    let mut found = Found {
        original,
        checks,
        written,
        problems: Vec::new(),
    };
    if let [said] = texts
        && written
        && said.when.is_empty()
        && original.takes_one_for_all()
    {
        found.text("other", &said.text);
        return found.problems;
    }
    let expected = original.expected();
    // Counts the translation chose for itself.
    let own = written && texts.iter().any(|said| counted(&said.when));
    let all = own && cover_all(texts);
    let mut seen: Vec<&str> = Vec::new();
    for when in &expected {
        let given: Vec<&Said> = texts.iter().filter(|said| said.when == *when).collect();
        let covered = all && form(when) == Some(Form::Plural);
        if given.is_empty() && (covered || own && counted(when)) {
            continue;
        }
        if given.is_empty() {
            let what = format!("there is no text for {}", named(when));
            if is_form(when) {
                found.add(Check::Plurals, when, what);
            } else {
                found.always(when, what);
            }
        }
        if given.len() > 1 {
            found.condition(when, "there is more than one text for it".to_owned());
        }
        for said in given {
            found.text(when, &said.text);
        }
    }
    for said in texts.iter().filter(|said| !expected.contains(&said.when)) {
        if own && counted(&said.when) {
            let twice = texts.iter().filter(|other| other.when == said.when).count() > 1;
            if twice && !seen.contains(&said.when.as_str()) {
                found.condition(&said.when, "there is more than one text for it".to_owned());
            }
            seen.push(&said.when);
            found.text(&said.when, &said.text);
            continue;
        }
        let what = format!("no text for {} is asked for", named(&said.when));
        found.condition(&said.when, what);
        found.text(&said.when, &said.text);
    }
    found.problems
}

/// What is wrong with `text` for being longer than `limit` lets it be, as
/// the limit counts.
#[must_use]
pub fn too_long(text: &str, limit: Limit) -> Option<String> {
    if !limit.exceeded(text) {
        return None;
    }
    let most = limit.most;
    Some(match limit.counted {
        Counted::Characters => {
            let length = text.chars().count();
            format!("the text has {length} characters, more than the {most} it may")
        }
        Counted::Bytes => {
            let length = text.len();
            format!("the text has {length} bytes, more than the {most} its place may hold")
        }
    })
}

/// The problems found so far.
struct Found<'a> {
    original: &'a Original,
    checks: &'a Checks,
    /// Whether a person wrote it.
    written: bool,
    problems: Vec<Problem>,
}

impl Found<'_> {
    /// A problem of `check`, as serious as `reef.toml` makes it.
    fn add(&mut self, check: Check, when: &str, what: String) {
        self.add_most(check, Severity::Error, when, what);
    }

    /// The same, no more serious than `most`.
    fn add_most(&mut self, check: Check, most: Severity, when: &str, what: String) {
        let severity = self.checks.severity(check, &self.original.into);
        if severity != Severity::Off {
            self.problems.push(Problem {
                check,
                severity: severity.min(most),
                when: when.to_owned(),
                what,
            });
        }
    }

    /// A text that is absent or empty: no translation of its condition.
    fn always(&mut self, when: &str, what: String) {
        self.problems.push(Problem {
            check: Check::Missing,
            severity: Severity::Error,
            when: when.to_owned(),
            what,
        });
    }

    /// A text whose condition is given twice, or not asked for: a problem
    /// of the plurals where the condition is a category, and of the syntax
    /// of the message where it is not.
    fn condition(&mut self, when: &str, what: String) {
        let check = if is_form(when) {
            Check::Plurals
        } else {
            Check::Syntax
        };
        self.add(check, when, what);
    }

    fn text(&mut self, when: &str, text: &str) {
        let source = self.original.source_of(when);
        if text.trim().is_empty() && !source.trim().is_empty() {
            self.always(when, "the text is empty".to_owned());
            return;
        }
        let marker = REDACTED.trim_end_matches(']');
        if text.contains(marker) && !source.contains(marker) {
            let what = "the text holds a redaction marker, where something was taken out";
            self.add(Check::Placeholders, when, what.to_owned());
        }
        match self.original.syntax {
            Syntax::Plain => self.plain(when, source, text),
            Syntax::Icu => self.parsed(when, source, text, mf::Syntax::One),
            Syntax::Mf2 => self.parsed(when, source, text, mf::Syntax::Two),
        }
        if let Some(what) = self.original.limit.and_then(|limit| too_long(text, limit)) {
            self.add(Check::Length, when, what);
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
            .original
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
    ///
    /// Where a helper hands the message values nobody knows, what is wrong only
    /// if a name goes on for all its letters is no more than a warning.
    fn compared(
        &mut self,
        when: &str,
        source: &str,
        text: &str,
        asked: &[placeholder::Placeholder],
        given: &[placeholder::Placeholder],
    ) {
        let original = self.original;
        let known: Read = original
            .texts
            .iter()
            .filter_map(|text| original.writes?.find(text.text.as_str()).ok())
            .flatten()
            .collect();
        let passed: Vec<&str> = original.passed.iter().map(String::as_str).collect();
        let compare = |asked: &[placeholder::Placeholder], passed: &[&str]| match original.writes {
            Some(Style::Laravel) => placeholder::compare_laravel_with(asked, given, passed),
            Some(style) => style.compare(asked, given),
            None => Vec::new(),
        };
        let strange = compare(&known, &passed);
        // One the message has not may be the count, written wrong.
        let miswritten = strange
            .iter()
            .any(|strange| strange.kind == MismatchKind::Unknown);
        let counted = !miswritten && only(when, &original.into);
        let found = compare(asked, &passed);
        let perhaps = if original.handed {
            shorter(asked, source, &found, text)
        } else {
            Vec::new()
        };
        let perhaps: Vec<&str> = perhaps.iter().map(String::as_str).collect();
        let certain = compare(asked, &perhaps);
        let is_certain = |one: &Mismatch| {
            let mut certain = certain.iter();
            certain.any(|other| other.kind == one.kind && other.span.start == one.span.start)
        };
        for mismatch in found {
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
            let written = of.get(mismatch.span.clone()).unwrap_or_default();
            if counted && mismatch.kind == MismatchKind::Missing && is_count(written) {
                continue;
            }
            if perhaps.is_empty() || is_certain(&mismatch) {
                self.add(Check::Placeholders, when, format!("`{written}` {what}"));
                continue;
            }
            let what = format!(
                "`{written}` {what}, unless the value has a shorter name: a helper of the app takes \
                 this key, and what it passes is not known; name the argument that holds it as \
                 `values` in the helper's `[[scan.call]]`"
            );
            self.add_most(Check::Placeholders, Severity::Warn, when, what);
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
        let known = &self.original.values;
        let (has, needs) = (given.values(), asked.values());
        let is_in = |value: &String, all: &[String]| all.iter().any(|one| alike(one, value));
        let strange = || has.iter().filter(|value| !is_in(value, known));
        for value in strange() {
            let what = format!("`{value}` is no placeholder of the message");
            self.add(Check::Placeholders, when, what);
        }
        let counted = strange().next().is_none() && only(when, &self.original.into);
        let left_out = |value: &&String| counted && is_count(value);
        let missing = needs.iter().filter(|value| !is_in(value, &has));
        for value in missing.filter(|value| !left_out(value)) {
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
        for what in links::compared(source, text, self.written) {
            self.add(Check::Markup, when, what);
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
        let mut findings = message.check(&self.original.into);
        if let Ok(source) = mf::Message::parse(source, syntax) {
            findings.extend(message.compare(&source));
        }
        let original = self.original;
        for finding in findings {
            // Its library holds an argument to what the message declares it as,
            // which the source may write more plainly than another language can.
            if original.library.is_some() && finding.kind == mf::FindingKind::OtherArgumentKind {
                continue;
            }
            let (check, said) = described(finding.kind);
            self.add(check, when, format!("{said}: `{}`", finding.name));
        }
        let library = original.library.iter();
        for fault in library.flat_map(|library| library.faults(&original.into, text)) {
            self.add(checked(fault.kind), when, fault.what);
        }
    }
}

/// The names a value may have for a placeholder of `source`, those `asked`, and
/// one of `text` that the message does not have, by what is `found` wrong with
/// it, to be the same: what the two start with alike, as `:hours` for `:hoursh`
/// and `:hourssa`.
fn shorter(asked: &[Placeholder], source: &str, found: &[Mismatch], text: &str) -> Vec<String> {
    let name = |of: &str, span: &mf::Span| -> String {
        let written = of.get(span.clone()).unwrap_or_default();
        written.trim_start_matches(':').to_lowercase()
    };
    let strange = found.iter().filter(|one| one.kind == MismatchKind::Unknown);
    let strange: Vec<String> = strange.map(|one| name(text, &one.span)).collect();
    let mut names = Vec::new();
    for asked in asked.iter().map(|one| name(source, &one.span)) {
        for strange in &strange {
            let alike = asked.chars().zip(strange.chars());
            let alike = alike.take_while(|(one, other)| one == other);
            let alike: String = alike.map(|(one, _)| one).collect();
            if !alike.is_empty() {
                names.push(alike);
            }
        }
    }
    names
}

/// Whether the placeholder `written` is the count the plurals go by:
/// `:count`, `{{count, number}}` or `{n}`.
fn is_count(written: &str) -> bool {
    let mut names = written.split(|c: char| !c.is_alphanumeric() && c != '_');
    let name = names.find(|name| !name.is_empty());
    name.is_some_and(|name| name.eq_ignore_ascii_case("count") || name == "n")
}

/// Whether two placeholders a scan finds are the same: `:Name` and `:NAME` are
/// `:name`, written as its place asks.
fn alike(one: &str, other: &str) -> bool {
    one == other
        || one.starts_with(':') && other.starts_with(':') && {
            let small = |written: &str| written.to_lowercase();
            small(one) == small(other)
        }
}

/// Whether `when` chooses by a plural or ordinal category.
fn is_form(when: &str) -> bool {
    when.split('&').any(|part| form(part).is_some())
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

/// The check a fault of `kind` fails.
pub(crate) const fn checked(kind: FaultKind) -> Check {
    match kind {
        FaultKind::Argument => Check::Placeholders,
        FaultKind::Message => Check::Syntax,
    }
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

#[cfg(test)]
pub(crate) mod tests;
