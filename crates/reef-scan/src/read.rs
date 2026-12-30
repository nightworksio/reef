//! Usages, from the facts of a source, for every language alike.

use lunarlight_facts::{
    Call, CallKind, DeclarationKind, Facts, Kind, Literal, Location, Piece, Position, Quote, Text,
    Value,
};
use reef_config::{Call as Taker, Callee, Framework};

use crate::bound::Bounds;
use crate::pattern::Part;
use crate::source::Source;
use crate::{Confidence, Mention, Pattern, Problem, Scanned, Usage, Written, i18next};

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

/// What reads the usages of one file.
pub(crate) struct Reader<'a> {
    pub(crate) file: &'a str,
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
    /// A reader of `file`.
    pub(crate) fn new(file: &'a str, calls: Vec<&'a Taker>) -> Self {
        Self {
            file,
            calls,
            evidence: true,
            component: None,
            found: Scanned::default(),
        }
    }

    /// Keeps that what is at `at` could not be read.
    pub(crate) fn problem(&mut self, at: Location, code: &'static str, message: String) {
        self.found.problems.push(Problem {
            file: self.file.to_owned(),
            at,
            code,
            message,
        });
    }

    /// Keeps the usages in the file, whose text is `text` and whose facts are
    /// `facts`, and what could not be read of it.
    pub(crate) fn read(&mut self, text: &str, facts: &Facts) {
        for error in &facts.errors {
            self.problem(*error.at(), error.kind(), error.message().to_owned());
        }
        for literal in &facts.strings {
            if let Some(key) = mentioned(literal) {
                let file = self.file.to_owned();
                let at = literal.at;
                self.found.mentions.push(Mention { file, at, key });
            }
        }
        let source = Source::of(facts);
        let scopes = i18next::scopes(&source);
        let bounds = Bounds::of(&source);
        for (index, call) in facts.calls.iter().enumerate() {
            let Some(written) = call.name.as_deref() else {
                continue;
            };
            let bound = bounds.of_call(&source, call);
            let name = match bound {
                Some(bound) => bound.name.to_owned(),
                None => called(call.kind, written),
            };
            let on = call.on.and_then(|on| on.text(text)).map(receiver);
            let takers = self.calls.iter().copied();
            let takers: Vec<&Taker> = takers
                .filter(|t| takes(&t.callee, call, &name, on))
                .collect();
            for taker in takers {
                let shown = match bound {
                    Some(_) => written.to_owned(),
                    None => shown(&taker.callee, &name, on),
                };
                let found = Found {
                    index,
                    call,
                    taker,
                    shown,
                    trust: self.trust(taker, on),
                    setup: bound.map(|bound| bound.setup),
                };
                self.usages(&source, &scopes, &found);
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
    fn usages(&mut self, source: &Source<'_>, scopes: &i18next::Scopes, found: &Found<'_>) {
        let Found { call, taker, .. } = found;
        let Some((key, value)) = argument(call, taker) else {
            return;
        };
        let framework = taker.framework;
        let component = (self.component.clone()).or_else(|| component(source, call.within));
        let mut variables = variables(call, key, taker);
        let whole = replaced(call, key, taker);
        let laravel = matches!(framework, Framework::Laravel | Framework::Blade);
        let handed = laravel && whole.is_none() && !is_own(&taker.callee);
        // Laravel passes the count it chooses a text by.
        if whole == Some(Replaced::Counted) && !variables.iter().any(|name| name == "count") {
            variables.push("count".to_owned());
        }
        let fallback = falls_back(call, key, framework);
        for (written, sure) in keys(source, found.index, value) {
            let targets = if framework == Framework::I18next {
                i18next::targets(source, scopes, found, key, &written)
            } else {
                match &written {
                    Written::Unknown => Vec::new(),
                    written => vec![written.pattern()],
                }
            };
            self.found.usages.push(Usage {
                file: self.file.to_owned(),
                at: call.at,
                framework,
                call: found.shown.clone(),
                key: written,
                targets,
                confidence: sure.min(found.trust),
                component: component.clone(),
                variables: variables.clone(),
                whole: whole.is_some(),
                handed,
                fallback,
            });
        }
    }
}

/// A call that takes a key, as it was found.
pub(crate) struct Found<'a> {
    /// Its place in the facts.
    index: usize,
    pub(crate) call: &'a Call,
    taker: &'a Taker,
    /// What is called, as the usage names it.
    shown: String,
    trust: Confidence,
    /// Where the call starts that gave the code what is called, where one is
    /// known to have.
    pub(crate) setup: Option<usize>,
}

/// What a call of `kind` calls, as a [`Callee`] writes it, where the code
/// writes `written`.
pub(crate) fn called(kind: CallKind, written: &str) -> String {
    match kind {
        CallKind::Directive => format!("@{written}"),
        CallKind::Element => written.to_owned(),
        _ => last(written).to_owned(),
    }
}

/// A name without what leads to it: `__` of `\__`, `t` of `rust_i18n::t`.
fn last(name: &str) -> &str {
    name.rsplit(['\\', ':']).next().unwrap_or(name)
}

/// The name of what a method is called on, without what leads to it:
/// `global` of `i18n.global`, `translator` of `$this->translator`.
pub(crate) fn receiver(on: &str) -> &str {
    let last = on.rsplit(['.', '>', '\\', ':']).next().unwrap_or(on);
    last.trim_start_matches('$')
}

/// Whether `call`, of what is called `name` on `on`, is one of `callee`.
pub(crate) fn takes(callee: &Callee, call: &Call, name: &str, on: Option<&str>) -> bool {
    match (callee, call.kind) {
        // A directive's name starts with `@`, and a function's never does.
        (Callee::Function(function), CallKind::Function | CallKind::Directive)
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
fn shown(callee: &Callee, name: &str, on: Option<&str>) -> String {
    let name = name.to_owned();
    let on = on.unwrap_or_default().to_owned();
    match callee {
        Callee::Static { .. } => Callee::Static { class: on, name },
        Callee::Method { .. } => Callee::Method { on: Some(on), name },
        Callee::Element { attribute, .. } => Callee::Element {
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
        Kind::Joined(values) => written(values.iter().flat_map(joined).collect())
            .into_iter()
            .collect(),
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
        Kind::Choice(values) => {
            let each = values.iter().flat_map(|value| keys(source, call, value));
            one_of(each.map(|(key, _)| key))
        }
        // Something with a literal in it that it may be, such as the right
        // side of `&&` or of an assignment.
        Kind::Other => {
            let each = literals(source, call, value).filter_map(|literal| literal.text.value());
            let each = each.filter(|key| !key.is_empty());
            one_of(each.map(|key| Written::Literal(key.to_owned())))
        }
        Kind::Call => {
            let formatted = printf(source, value).and_then(written);
            vec![formatted.unwrap_or((Written::Unknown, Confidence::Low))]
        }
        Kind::Number | Kind::Boolean(_) | Kind::Null | Kind::Function => Vec::new(),
        _ => vec![(Written::Unknown, Confidence::Low)],
    }
}

/// The keys of a value that is one of `each`: those of which something is
/// written out, or else one that is unknown.
fn one_of(each: impl Iterator<Item = Written>) -> Vec<(Written, Confidence)> {
    let known: Vec<(Written, Confidence)> = each
        .filter(|key| *key != Written::Unknown)
        .map(|key| (key, Confidence::Medium))
        .collect();
    if known.is_empty() {
        vec![(Written::Unknown, Confidence::Low)]
    } else {
        known
    }
}

/// The parts of a key that `value` formats with PHP's `sprintf` or
/// `vsprintf`, from a format that is written out: `sprintf('errors.%s', $x)`
/// is `errors.` and `*`.
fn printf(source: &Source<'_>, value: &Value) -> Option<Vec<Part>> {
    let call = source.call(value)?;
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

/// The parts of one of the values that are joined into a key: `'a.' . $b` is
/// `a.` and `*`.
fn joined(value: &Value) -> Vec<Part> {
    match &value.kind {
        Kind::Text(text) => parts(text),
        _ => vec![Part::Any],
    }
}

/// The literals inside `value` that are its own, and not those of a call, a
/// key or a comparison in it.
fn literals<'f>(
    source: &Source<'f>,
    call: usize,
    value: &Value,
) -> impl Iterator<Item = &'f Literal> {
    source.literals(value).filter(move |literal| {
        // What a value is compared with, in `$a === 'x' ? 'k.a' : 'k.b'`, is
        // no key it may be.
        match literal.position {
            Position::Argument { call: of, .. } => of == call,
            Position::Key | Position::Compared => false,
            _ => true,
        }
    })
}

/// The key a literal may be, where it has the shape of one: no space, and a
/// dot or a `::` that is not at its start. A literal that is the start of a
/// longer text, as in `'errors.' . $code`, or that ends where a key goes on,
/// as `'errors.'` kept in a constant does, is a pattern.
/// The text of a page, outside its code, is read by people and is none.
fn mentioned(literal: &Literal) -> Option<Written> {
    let page = literal.position == Position::Output && literal.text.quote == Quote::Bare;
    if page || literal.position == Position::Module {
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

/// The names of the values a call passes into the message, beside its key: in
/// any argument, or in the one `taker` says holds them.
fn variables(call: &Call, key: usize, taker: &Taker) -> Vec<String> {
    let framework = taker.framework;
    if call.kind == CallKind::Element {
        return Vec::new();
    }
    let mut names = Vec::new();
    let others = call
        .arguments
        .iter()
        .enumerate()
        .filter(|(at, _)| *at != key && taker.values.is_none_or(|values| *at == values));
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

/// What a call of Laravel's replaces in its text, where the code says all of
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Replaced {
    /// The values it passes.
    Passed,
    /// Those, and the count that a text is chosen by.
    Counted,
}

/// Whether what a call passes into its text is all written out: a list whose
/// every name is, or none. One that is built, that takes another in, or that
/// has a function in it, which Laravel writes for a tag, is not known whole.
///
/// Only of what Laravel has itself, and of a helper that `reef.toml` says takes
/// its values in one argument: any other may do as it likes.
fn replaced(call: &Call, key: usize, taker: &Taker) -> Option<Replaced> {
    let (place, counted) = match taker.values {
        // What a helper calls its arguments is its own.
        Some(_) if call.arguments.iter().any(|given| given.name.is_some()) => return None,
        Some(values) => (values, false),
        None => {
            let counted = counts(&taker.callee)?;
            (key + 1 + usize::from(counted), counted)
        }
    };
    if call.arguments.iter().any(|given| given.spread) {
        return None;
    }
    let mut given = call.arguments.iter().enumerate();
    let replace = given.find(|(at, given)| match &given.name {
        Some(name) => name == "replace",
        None => *at == place,
    });
    let known = match replace.map(|(_, given)| &given.value.kind) {
        None => true,
        Some(Kind::Array(elements)) => elements.iter().all(|element| {
            let named = element.key.as_ref().and_then(text).is_some();
            named && !element.spread && element.value.kind != Kind::Function
        }),
        Some(_) => false,
    };
    known.then_some(if counted {
        Replaced::Counted
    } else {
        Replaced::Passed
    })
}

/// Whether what Laravel has itself to show a text with chooses it by a count.
/// Nothing for anything else.
fn counts(callee: &Callee) -> Option<bool> {
    let (class, name) = match callee {
        Callee::Function(name) => ("", name.as_str()),
        Callee::Static { class, name } => (class.as_str(), name.as_str()),
        _ => return None,
    };
    match (class, name) {
        ("", "__" | "trans" | "@lang") | ("Lang", "get") => Some(false),
        ("", "trans_choice" | "@choice") | ("Lang", "choice") => Some(true),
        _ => None,
    }
}

/// Whether `callee` is something of Laravel's: what shows a text, and what only
/// asks whether there is one and passes nothing into it.
fn is_own(callee: &Callee) -> bool {
    let asks = matches!(callee, Callee::Static { class, name }
        if class == "Lang" && matches!(name.as_str(), "has" | "hasForLocale"));
    asks || counts(callee).is_some()
}

/// Whether a call says what is shown where there is no text for its key:
/// i18next and vue-i18n take a text after the key, or one among the options,
/// and what a `<Trans>` holds is one.
fn falls_back(call: &Call, key: usize, framework: Framework) -> bool {
    if !matches!(framework, Framework::I18next | Framework::VueI18n) {
        return false;
    }
    if call.kind == CallKind::Element {
        return framework == Framework::I18next;
    }
    let mut others = call.arguments.iter().enumerate();
    others.any(|(at, given)| {
        at != key
            && match &given.value.kind {
                Kind::Text(_) | Kind::Joined(_) => true,
                Kind::Array(elements) => elements.iter().any(|element| {
                    let name = element.key.as_ref().and_then(text);
                    matches!(name, Some("defaultValue" | "default"))
                }),
                _ => false,
            }
    })
}

/// The function, method or class a fact is in: `Class::method`.
fn component(source: &Source<'_>, within: Option<usize>) -> Option<String> {
    let mut named = source
        .ancestors(within)
        .filter(|declaration| declaration.name.is_some());
    let inner = named.next()?;
    let name = inner.name.clone().unwrap_or_default();
    let owner = named.find(|outer| OWNERS.contains(&outer.kind));
    let owner = owner.filter(|_| inner.kind == DeclarationKind::Method);
    Some(match owner.and_then(|owner| owner.name.as_deref()) {
        Some(owner) => format!("{owner}::{name}"),
        None => name,
    })
}
