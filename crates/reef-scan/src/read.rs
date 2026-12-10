//! Usages, from the facts of a source, for every language alike.

use std::ops::Range;

use lunarlight_facts::{
    Call, CallKind, Declaration, DeclarationKind, Facts, Kind, Lines, Literal, Location, Piece,
    Position, Text, Value,
};
use reef_config::{Call as Taker, Callee, Framework};

use crate::pattern::Part;
use crate::{Confidence, Mention, Pattern, Problem, Scanned, Usage, Written, i18next};

/// What a part of a Blade template that is a directive is called in the PHP
/// it is read as.
pub(crate) const DIRECTIVE: &str = "__reef_directive";

/// Functions that other code may have too, which are a framework's only in a
/// file that names it.
const GENERIC: [&str; 4] = ["t", "tc", "te", "tm"];

/// The objects whose `t` is a framework's wherever it is called.
const RECEIVERS: [&str; 3] = ["i18n", "i18next", "global"];

/// What i18next is told beside a key, which is no value of the message.
const OPTIONS: [&str; 14] = [
    "ns",
    "context",
    "defaultValue",
    "lng",
    "lngs",
    "fallbackLng",
    "keyPrefix",
    "returnObjects",
    "returnDetails",
    "joinArrays",
    "postProcess",
    "interpolation",
    "skipInterpolation",
    "ordinal",
];

/// The declarations whose methods are named after them.
const OWNERS: [DeclarationKind; 6] = [
    DeclarationKind::Class,
    DeclarationKind::Struct,
    DeclarationKind::Trait,
    DeclarationKind::Enum,
    DeclarationKind::Interface,
    DeclarationKind::Implementation,
];

/// A source that facts read: a whole file, or a part of a Blade template
/// written as PHP.
pub(crate) struct Source<'a> {
    /// What was read.
    pub(crate) text: &'a str,
    pub(crate) facts: &'a Facts,
    /// Where the file's own bytes start in `text`.
    pub(crate) at: usize,
    /// Which bytes of the file they are.
    pub(crate) region: Range<usize>,
    /// The directive that `text` calls [`DIRECTIVE`], with its name and its
    /// bytes in the file.
    pub(crate) directive: Option<(&'a str, Range<usize>)>,
    /// Whether what could not be read is reported.
    pub(crate) report: bool,
}

impl<'a> Source<'a> {
    /// A whole file.
    pub(crate) fn whole(text: &'a str, facts: &'a Facts) -> Self {
        Self {
            text,
            facts,
            at: 0,
            region: 0..text.len(),
            directive: None,
            report: true,
        }
    }
}

/// What reads the usages of one file.
pub(crate) struct Reader<'a> {
    pub(crate) file: &'a str,
    pub(crate) lines: Lines<'a>,
    /// What takes a key in this file.
    pub(crate) calls: Vec<&'a Taker>,
    /// Whether the file names its framework, so that a `t` is one.
    pub(crate) evidence: bool,
    /// What every usage of the file is in, where the file is one thing: a
    /// component of Vue, or a view.
    pub(crate) component: Option<String>,
    pub(crate) found: Scanned,
}

impl<'a> Reader<'a> {
    /// A reader of `file`, whose text is `text`.
    pub(crate) fn new(file: &'a str, text: &'a str, calls: Vec<&'a Taker>) -> Self {
        Self {
            file,
            lines: Lines::new(text),
            calls,
            evidence: true,
            component: None,
            found: Scanned::default(),
        }
    }

    /// Where `at` in `source` is in the file.
    fn place(&self, source: &Source<'_>, at: Location) -> Location {
        let end = source.at + source.region.len();
        let shift = |byte: usize| byte.clamp(source.at, end) - source.at + source.region.start;
        self.lines.locate(shift(at.start)..shift(at.end))
    }

    /// Keeps that what is at `at` in the file could not be read.
    pub(crate) fn problem(&mut self, at: Range<usize>, code: &'static str, message: String) {
        let at = self.lines.locate(at);
        self.found.problems.push(Problem {
            file: self.file.to_owned(),
            at,
            code,
            message,
        });
    }

    /// Keeps the usages in `source`, and what could not be read of it.
    pub(crate) fn read(&mut self, source: &Source<'_>) {
        if source.report {
            for error in &source.facts.errors {
                let at = self.place(source, *error.at());
                self.problem(at.range(), error.kind(), error.message().to_owned());
            }
        }
        for literal in &source.facts.strings {
            if let Some(key) = mentioned(literal) {
                let at = self.place(source, literal.at);
                let file = self.file.to_owned();
                self.found.mentions.push(Mention { file, at, key });
            }
        }
        let scopes = i18next::scopes(source.facts);
        for (index, call) in source.facts.calls.iter().enumerate() {
            let Some(written) = call.name.as_deref() else {
                continue;
            };
            let directive = (source.directive.as_ref())
                .filter(|_| call.kind == CallKind::Function && written == DIRECTIVE);
            let name = match (directive, call.kind) {
                (Some((name, _)), _) => format!("@{name}"),
                (None, CallKind::Element) => written.to_owned(),
                (None, _) => last(written).to_owned(),
            };
            let on = call.on.and_then(|on| on.text(source.text)).map(receiver);
            let takers = self.calls.iter().copied();
            let takers: Vec<&Taker> = takers.filter(|t| takes(t, call, &name, on)).collect();
            for taker in takers {
                let at = match directive {
                    Some((_, at)) => self.lines.locate(at.clone()),
                    None => self.place(source, call.at),
                };
                let found = Found {
                    index,
                    call,
                    taker,
                    shown: shown(&taker.callee, call, &name, on),
                    trust: self.trust(taker, on),
                    at,
                };
                self.usages(source, &scopes, &found);
            }
        }
    }

    /// How sure a call of `taker` on `on` is to be one.
    fn trust(&self, taker: &Taker, on: Option<&str>) -> Confidence {
        let generic = match &taker.callee {
            Callee::Function(name) => GENERIC.contains(&name.as_str()) && !self.evidence,
            Callee::Method { on: None, name } => {
                !name.starts_with('$') && !on.is_some_and(|on| RECEIVERS.contains(&on))
            }
            _ => false,
        };
        if generic {
            Confidence::Medium
        } else {
            Confidence::High
        }
    }

    /// Keeps the usages of one call that takes a key.
    fn usages(&mut self, source: &Source<'_>, scopes: &[i18next::Scope], found: &Found<'_>) {
        let Found { call, taker, .. } = found;
        let Some((key, value)) = argument(call, taker) else {
            return;
        };
        let framework = taker.framework;
        let component = (self.component.clone()).or_else(|| component(source.facts, call.within));
        let variables = variables(call, key, framework);
        for (written, sure) in keys(source, found.index, value) {
            let targets = if framework == Framework::I18next {
                i18next::targets(source.facts, scopes, call, key, &written)
            } else {
                match &written {
                    Written::Unknown => Vec::new(),
                    written => vec![written.pattern()],
                }
            };
            self.found.usages.push(Usage {
                file: self.file.to_owned(),
                at: found.at,
                framework,
                call: found.shown.clone(),
                key: written,
                targets,
                confidence: sure.min(found.trust),
                component: component.clone(),
                variables: variables.clone(),
            });
        }
    }
}

/// A call that takes a key, as it was found.
struct Found<'a> {
    /// Its place in the facts.
    index: usize,
    call: &'a Call,
    taker: &'a Taker,
    /// What is called, as the usage names it.
    shown: String,
    trust: Confidence,
    /// Where it is in the file.
    at: Location,
}

/// A name without what leads to it: `__` of `\__`, `t` of `rust_i18n::t`.
fn last(name: &str) -> &str {
    name.rsplit(['\\', ':']).next().unwrap_or(name)
}

/// The name of what a method is called on, without what leads to it:
/// `global` of `i18n.global`, `translator` of `$this->translator`.
fn receiver(on: &str) -> &str {
    let last = on.rsplit(['.', '>', '\\', ':']).next().unwrap_or(on);
    last.trim_start_matches('$')
}

/// Whether `call`, of what is called `name` on `on`, is one of `taker`.
fn takes(taker: &Taker, call: &Call, name: &str, on: Option<&str>) -> bool {
    match (&taker.callee, call.kind) {
        (Callee::Function(function), CallKind::Function)
        | (Callee::Macro(function), CallKind::Macro) => function == name,
        (
            Callee::Static {
                class,
                name: function,
            },
            CallKind::Static,
        ) => function == name && on == Some(class.as_str()),
        (
            Callee::Method {
                on: object,
                name: method,
            },
            CallKind::Method,
        ) => {
            method == name
                && object
                    .as_deref()
                    .is_none_or(|object| Some(receiver(object)) == on)
        }
        (
            Callee::Element {
                name: element,
                attribute,
            },
            CallKind::Element,
        ) => {
            element.as_deref().is_none_or(|element| element == name)
                && (call.arguments.iter()).any(|given| given.name.as_ref() == Some(attribute))
        }
        _ => false,
    }
}

/// What is called, as a usage names it: as `taker` writes it, with the names
/// the code gives.
fn shown(callee: &Callee, call: &Call, name: &str, on: Option<&str>) -> String {
    let name = name.to_owned();
    let on = on.unwrap_or_default().to_owned();
    match callee {
        Callee::Static { .. } => Callee::Static { class: on, name },
        Callee::Method { .. } => Callee::Method { on: Some(on), name },
        Callee::Element { attribute, .. } if call.kind == CallKind::Element => Callee::Element {
            name: Some(name),
            attribute: attribute.clone(),
        },
        callee => callee.clone(),
    }
    .to_string()
}

/// The argument that holds the key, and its place.
fn argument<'c>(call: &'c Call, taker: &Taker) -> Option<(usize, &'c Value)> {
    let arguments = call.arguments.iter().enumerate();
    match &taker.callee {
        Callee::Element { attribute, .. } => arguments
            .filter(|(_, given)| given.name.as_ref() == Some(attribute))
            .map(|(index, given)| (index, &given.value))
            .next(),
        _ => (call.arguments.get(taker.key))
            .filter(|given| !given.spread)
            .map(|given| (taker.key, &given.value)),
    }
}

/// The keys `value` may be, as an argument of the call at `call`.
fn keys(source: &Source<'_>, call: usize, value: &Value) -> Vec<(Written, Confidence)> {
    match &value.kind {
        Kind::Text(text) => written(parts(text)).into_iter().collect(),
        Kind::Joined(_) => written(joined(source, call, value)).into_iter().collect(),
        Kind::Array(elements) => {
            // `v-t="{ path: 'key' }"`, and i18next's keys to try in turn.
            let path = elements
                .iter()
                .find(|element| element.key.as_ref().and_then(text) == Some("path"));
            if let Some(path) = path {
                keys(source, call, &path.value)
            } else if elements.iter().all(|element| element.key.is_none()) {
                let each = elements.iter();
                each.flat_map(|element| keys(source, call, &element.value))
                    .collect()
            } else {
                vec![(Written::Unknown, Confidence::Low)]
            }
        }
        Kind::Other | Kind::Choice(_) => {
            // One of several, such as either side of `? :`.
            let each = literals(source, call, value).filter_map(|literal| literal.text.value());
            let each: Vec<(Written, Confidence)> = each
                .filter(|key| !key.is_empty())
                .map(|key| (Written::Literal(key.to_owned()), Confidence::Medium))
                .collect();
            if each.is_empty() {
                vec![(Written::Unknown, Confidence::Low)]
            } else {
                each
            }
        }
        Kind::Call => {
            let formatted = printf(source, value).and_then(written);
            vec![formatted.unwrap_or((Written::Unknown, Confidence::Low))]
        }
        Kind::Number | Kind::Boolean(_) | Kind::Null | Kind::Function => Vec::new(),
        _ => vec![(Written::Unknown, Confidence::Low)],
    }
}

/// The parts of a key that `value` formats with PHP's `sprintf` or
/// `vsprintf`, from a format that is written out: `sprintf('errors.%s', $x)`
/// is `errors.` and `*`.
fn printf(source: &Source<'_>, value: &Value) -> Option<Vec<Part>> {
    let call = source
        .facts
        .calls
        .iter()
        .find(|call| call.at.range() == value.at.range())?;
    let name = last(call.name.as_deref()?);
    let format = (call.kind == CallKind::Function && matches!(name, "sprintf" | "vsprintf"))
        .then(|| call.arguments.first())
        .flatten()
        .and_then(|format| text(&format.value))?;
    let mut parts = Vec::new();
    let mut characters = format.chars();
    while let Some(character) = characters.next() {
        if character != '%' {
            parts.push(Part::Text(character.to_string()));
        } else if characters.clone().next() == Some('%') {
            characters.next();
            parts.push(Part::Text("%".to_owned()));
        } else {
            // A conversion ends with its letter: `%s`, `%1$s`, `%05.2f`.
            characters.find(char::is_ascii_alphabetic);
            parts.push(Part::Any);
        }
    }
    Some(parts)
}

/// The text of a value that is one written out.
pub(crate) fn text(value: &Value) -> Option<&str> {
    match &value.kind {
        Kind::Text(text) => text.value(),
        _ => None,
    }
}

/// The key that `parts` are, and how sure that is. An empty key is none.
fn written(parts: Vec<Part>) -> Option<(Written, Confidence)> {
    let pattern = Pattern::of(parts).outline();
    match pattern.as_literal() {
        Some("") => None,
        Some(key) => Some((Written::Literal(key.to_owned()), Confidence::High)),
        None if pattern.is_open() => Some((Written::Unknown, Confidence::Low)),
        None => Some((Written::Pattern(pattern), Confidence::Medium)),
    }
}

/// The parts of a literal: its text, and `*` for what is put into it.
fn parts(text: &Text) -> Vec<Part> {
    let parts = text.pieces.iter().map(|piece| match piece {
        Piece::Text(text) => Part::Text(text.clone()),
        _ => Part::Any,
    });
    parts.collect()
}

/// The literals inside `value` that are its own, and not those of a call, a
/// key or a comparison in it.
fn literals<'s>(
    source: &'s Source<'_>,
    call: usize,
    value: &Value,
) -> impl Iterator<Item = &'s Literal> {
    let (start, end) = (value.at.start, value.at.end);
    source.facts.strings.iter().filter(move |literal| {
        // What a value is compared with, in `$a === 'x' ? 'k.a' : 'k.b'`, is
        // no key it may be.
        let ours = match literal.position {
            Position::Argument { call: of, .. } => of == call,
            Position::Key | Position::Compared => false,
            _ => true,
        };
        ours && literal.at.start >= start && literal.at.end <= end
    })
}

/// The parts of text joined of literals and other values: `'a.' . $b` is
/// `a.` and `*`.
fn joined(source: &Source<'_>, call: usize, value: &Value) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut at = value.at.start;
    let between = |from: usize, to: usize, parts: &mut Vec<Part>| {
        let gap = source.text.get(from..to).unwrap_or_default();
        if !matches!(gap.trim(), "" | "." | "+") {
            parts.push(Part::Any);
        }
    };
    for literal in literals(source, call, value) {
        between(at, literal.at.start, &mut parts);
        parts.extend(self::parts(&literal.text));
        at = literal.at.end;
    }
    between(at, value.at.end, &mut parts);
    parts
}

/// The key a literal may be, where it has the shape of one: no space, and a
/// dot or a `::` that is not at its start. A literal that is the start of a
/// longer text, as in `'errors.' . $code`, or that ends where a key goes on,
/// as `'errors.'` kept in a constant does, is a pattern.
fn mentioned(literal: &Literal) -> Option<Written> {
    if literal.position == Position::Module {
        return None;
    }
    let parts = parts(&literal.text);
    let Some(Part::Text(first)) = parts.first() else {
        return None;
    };
    let name = |character: char| character.is_alphanumeric() || "_-.:".contains(character);
    let shaped = (first.contains('.') || first.contains("::"))
        && first.chars().all(name)
        && !first.starts_with(['.', ':', '-'])
        && !first.contains("..")
        && first.len() <= 200;
    let open = parts.len() > 1 || first.ends_with(['.', '_', '-', ':']);
    shaped.then(|| {
        if open {
            Written::Pattern(Pattern::literal(first).then_any(""))
        } else {
            Written::Literal(first.clone())
        }
    })
}

/// The names of the values a call passes into the message, beside its key.
fn variables(call: &Call, key: usize, framework: Framework) -> Vec<String> {
    if call.kind == CallKind::Element {
        return Vec::new();
    }
    let mut names = Vec::new();
    let others = call
        .arguments
        .iter()
        .enumerate()
        .filter(|(at, _)| *at != key);
    for (_, given) in others {
        if call.kind == CallKind::Macro {
            names.extend(given.name.clone());
        }
        if let Kind::Array(elements) = &given.value.kind {
            let keyed = elements
                .iter()
                .filter_map(|element| element.key.as_ref().and_then(text));
            let option = |name: &&str| framework == Framework::I18next && OPTIONS.contains(name);
            names.extend(keyed.filter(|name| !option(name)).map(str::to_owned));
        }
    }
    names
}

/// The declarations `within` is in, from the innermost out.
pub(crate) fn ancestors(
    facts: &Facts,
    within: Option<usize>,
) -> impl Iterator<Item = &Declaration> {
    let declaration = |within: Option<usize>| within.and_then(|at| facts.declarations.get(at));
    std::iter::successors(declaration(within), move |inner| declaration(inner.within))
        .take(facts.declarations.len())
}

/// The function, method or class a fact is in: `Class::method`.
fn component(facts: &Facts, within: Option<usize>) -> Option<String> {
    let mut named = ancestors(facts, within).filter(|declaration| declaration.name.is_some());
    let inner = named.next()?;
    let name = inner.name.clone().unwrap_or_default();
    let owner = named.find(|outer| OWNERS.contains(&outer.kind));
    let owner = owner.filter(|_| inner.kind == DeclarationKind::Method);
    Some(match owner.and_then(|owner| owner.name.as_deref()) {
        Some(owner) => format!("{owner}::{name}"),
        None => name,
    })
}
