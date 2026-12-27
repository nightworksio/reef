//! The texts code shows to a person as they are written there: those of a
//! page, of an attribute that is read, and those handed to a call that shows
//! them ([`crate::shows`]).
//!
//! A value is looked at as it stands: a text, texts joined with others, the
//! texts one of which is there, and those of a list. What a call answers is
//! not, so a text handed to a translation is none. Neither is what
//! `lunarlight-prose` takes for a token, what a comment that starts with
//! `reef-ignore` covers, nor what is in an element that holds code.

use std::collections::BTreeSet;

use lunarlight_facts::{
    Call, CallKind, Covers, Directed, Fact, Facts, Kind, Literal, Location, Piece, Position, Quote,
    Text, Value,
};
use lunarlight_xml::{Event, Options, Reader, html};
use reef_config::Callee;

use crate::read::{called, receiver, takes, text};
use crate::shows::{In, Shower, Showing, Slot};
use crate::{Language, Phrase, Settings};

/// What a directive in a comment starts with: `reef-ignore`.
const TOOL: &str = "reef";

/// The classes of an element that shows code, or whose text is the name of an
/// icon.
const CLASSES: [&str; 3] = ["font-mono", "material-icons", "material-symbols"];

/// What a text has that is markup nobody read: what is left of a tag whose name
/// the page writes, `<{{ $level }} class="a">`, and the page in `@verbatim`,
/// which is another's template.
const MARKUP: [&str; 3] = ["=\"", "</", "{{"];

/// The directives of a Blade template that is a page, or a part of one, though
/// it may have no element: a mail in Markdown has none.
const PARTS: [&str; 3] = ["component", "extends", "section"];

/// The rule a directive may name, as `[checks]` names it.
const RULE: &str = "hardcoded";

/// What stands for a value the code puts into a text.
const PUT: char = '…';

/// How deep the elements of a page are read. Those deeper are read beside each
/// other.
const DEEP: usize = 128;

/// The texts in the file at `path`, whose text is `source` and whose facts are
/// `facts`, in its order: none where none are looked for.
pub(crate) fn of(
    settings: &Settings,
    path: &str,
    language: Language,
    source: &str,
    facts: &Facts,
) -> Vec<Phrase> {
    let Some(showing) = settings.shows(path) else {
        return Vec::new();
    };
    let page = Page {
        showing,
        language,
        source,
        facts,
    };
    let Some(passed) = page.passed(settings) else {
        return Vec::new();
    };
    let mut found = page.shown();
    found.extend(page.given());
    found.sort_by_key(|said| said.start);
    let kept = found
        .into_iter()
        .filter(|said| showing.tells(&said.text.replace(PUT, " ")) && !passed.hold(said));
    let phrases = kept.map(|said| Phrase {
        file: path.to_owned(),
        line: said.line,
        text: said.text,
    });
    phrases.collect()
}

/// A text that may be shown.
struct Said {
    start: usize,
    /// The line of its first word.
    line: usize,
    /// Its text, its blanks each one space.
    text: String,
}

impl Said {
    /// `written`, which starts at `at`. The text of a page, which `bare` is, may
    /// start with blanks, on a line before that of its first word.
    fn of(at: &Location, bare: bool, written: &str) -> Self {
        let blanks = written.chars().take_while(|c| bare && c.is_whitespace());
        let above = blanks.filter(|blank| *blank == '\n').count();
        let words: Vec<&str> = written.split_whitespace().collect();
        Self {
            start: at.start,
            line: at.position.line + above,
            text: words.join(" "),
        }
    }
}

/// Parts of a source, by where each starts and ends, none in another.
struct Spans(Vec<(usize, usize)>);

impl Spans {
    /// What `each` cover together.
    fn of(mut each: Vec<(usize, usize)>) -> Self {
        each.sort_unstable();
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for (start, end) in each {
            match spans.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => spans.push((start, end)),
            }
        }
        Self(spans)
    }

    /// Whether `at` is in one of them.
    fn hold(&self, at: usize) -> bool {
        let after = self.0.partition_point(|(start, _)| *start <= at);
        let last = after.checked_sub(1).and_then(|last| self.0.get(last));
        last.is_some_and(|(_, end)| at < *end)
    }
}

/// What of a source is passed over.
struct Passed {
    bytes: Spans,
    lines: Spans,
}

impl Passed {
    fn hold(&self, said: &Said) -> bool {
        self.bytes.hold(said.start) || self.lines.hold(said.line)
    }
}

/// A source that is looked through.
struct Page<'a> {
    showing: &'a Showing,
    language: Language,
    source: &'a str,
    facts: &'a Facts,
}

impl Page<'_> {
    /// What is passed over: what a directive covers, a comment, and what an
    /// element that is no text holds. None where a directive covers the file.
    fn passed(&self, settings: &Settings) -> Option<Passed> {
        let comments = self.facts.comments.iter();
        let mut bytes: Vec<(usize, usize)> = comments
            .map(|comment| (comment.at.start, comment.at.end))
            .collect();
        let mut lines = Vec::new();
        let mut directed_at = BTreeSet::new();
        let directives = self.facts.directives(self.source, TOOL);
        for directed in directives.iter().filter(|directed| names_ours(directed)) {
            match directed.covers {
                Covers::File => return None,
                Covers::Lines { first, last } => lines.push((first, last + 1)),
                Covers::Unclosed { first } => lines.push((first, usize::MAX)),
                _ => {}
            }
            match self.stands_on(directed) {
                Some(Fact::Call(at)) => {
                    directed_at.insert(at);
                }
                Some(Fact::Declaration(at)) => {
                    let declaration = self.facts.declarations.get(at);
                    bytes.extend(declaration.map(|of| (of.at.start, of.at.end)));
                }
                Some(Fact::Exit(at)) => {
                    let exit = self.facts.exits.get(at);
                    bytes.extend(exit.map(|of| (of.at.start, of.at.end)));
                }
                _ => {}
            }
        }
        let keyed = settings.calls(self.language.frameworks());
        let keyed: Vec<&Callee> = keyed.into_iter().map(|taker| &taker.callee).collect();
        let mut end = 0;
        // One inside another that is passed over is passed over with it, so no
        // part of the page is read twice.
        for (at, call) in self.facts.calls.iter().enumerate() {
            let element = call.kind == CallKind::Element;
            let passed = directed_at.contains(&at) || (element && self.holds_none(call, &keyed));
            if call.at.start >= end && passed {
                end = if element { self.end(call) } else { call.at.end };
                bytes.push((call.at.start, end));
            }
        }
        Some(Passed {
            bytes: Spans::of(bytes),
            lines: Spans::of(lines),
        })
    }

    /// What `directed` stands before, and is about the whole of: the element,
    /// the call, the statement or the declaration that starts on the line after
    /// it.
    fn stands_on(&self, directed: &Directed) -> Option<Fact> {
        let comment = self.facts.comments.get(directed.comment)?;
        let next = match directed.covers {
            Covers::Lines { first, .. } => first > comment.at.position.line,
            _ => false,
        };
        directed.on.filter(|_| next)
    }

    /// The byte after `element`'s closing tag.
    fn end(&self, element: &Call) -> usize {
        let at = element.at;
        if (at.text(self.source)).is_some_and(|written| written.ends_with("/>")) {
            return at.end;
        }
        let rest = self.source.get(at.start..).unwrap_or_default();
        let mut reader = Reader::new(rest, Options::new(DEEP).html().flat());
        loop {
            match reader.read() {
                Ok(Event::End(tag)) if reader.depth() == 0 => {
                    return at.end.max(at.start + tag.end);
                }
                Ok(Event::Eof) | Err(_) => return self.source.len(),
                Ok(_) => {}
            }
        }
    }

    /// Whether what `element` holds is no text to translate: code, a script,
    /// the name of an icon, what the page says is not translated, or what is
    /// shown where there is no text for the key it asks for by one of `keyed`.
    fn holds_none(&self, element: &Call, keyed: &[&Callee]) -> bool {
        let name = element.name.as_deref().unwrap_or_default();
        let given = |named: &str| {
            let mut given = element.arguments.iter();
            let given = given.find(|given| given.name.as_deref() == Some(named))?;
            text(&given.value)
        };
        let asks = |callee: &&Callee| match callee {
            Callee::Element { name: Some(of), .. } => of == name,
            callee => takes(callee, element, name, None),
        };
        matches!(name, "script" | "style")
            || self.showing.passes(name)
            || given("translate") == Some("no")
            || given("class").is_some_and(|class| CLASSES.iter().any(|of| class.contains(of)))
            || keyed.iter().any(asks)
    }

    /// The text of the page, and what its code writes into it.
    fn shown(&self) -> Vec<Said> {
        // A script of PHP without a page writes to a terminal or a file, and a
        // template without one is a script or a list for a machine.
        let part = |call: &Call| {
            let name = call.name.as_deref().unwrap_or_default();
            call.kind == CallKind::Element
                || (call.kind == CallKind::Directive && PARTS.contains(&name))
        };
        let page = match self.language {
            Language::Php | Language::Blade => self.facts.calls.iter().any(part),
            Language::Script(_) => true,
            Language::Rust => false,
        };
        let shown = self.facts.strings.iter();
        let shown = shown.filter(|literal| page && literal.position == Position::Output);
        let shown = shown.map(|literal| self.output(literal));
        let markup = |said: &Said| MARKUP.iter().any(|mark| said.text.contains(mark));
        shown.filter(|said| !markup(said)).collect()
    }

    /// The text of `literal`, which the page shows.
    fn output(&self, literal: &Literal) -> Said {
        let bare = literal.text.quote == Quote::Bare;
        let mut said = Said::of(&literal.at, bare, &put(&literal.text));
        if bare {
            said.text = escaped(&said.text);
            if self.language == Language::Blade {
                // A directive Blade does not know is text to it, and is one of
                // the app's.
                let words = said.text.split(' ');
                let words: Vec<&str> = words.filter(|word| !word.starts_with('@')).collect();
                said.text = words.join(" ");
            }
        }
        said
    }

    /// The texts that calls and elements which show one are given.
    fn given(&self) -> Vec<Said> {
        let showers = self.showing.showers.iter();
        let showers: Vec<&Shower> = showers.filter(|shower| self.holds(shower.holds)).collect();
        let translated = self.translated();
        let mut found = Vec::new();
        for call in &self.facts.calls {
            let Some(written) = call.name.as_deref() else {
                continue;
            };
            let element = call.kind == CallKind::Element;
            let attributes = call.arguments.iter().filter(|given| {
                let name = given.name.as_deref().unwrap_or_default();
                element && self.showing.attribute(name)
            });
            let mut values: Vec<&Value> = attributes.map(|given| &given.value).collect();
            let name = called(call.kind, written);
            let on = call.on.and_then(|on| on.text(self.source)).map(receiver);
            if !translated.contains(&call.at.start) {
                let given = showers.iter().filter_map(|shower| {
                    let made = Callee::Function(name.clone()) == shower.callee
                        && call.kind == CallKind::New;
                    (made || takes(&shower.callee, call, &name, on))
                        .then(|| handed(call, shower))
                        .flatten()
                });
                values.extend(given);
            }
            for value in values {
                let from = found.len();
                texts(value, &mut found);
                if element {
                    for said in found.iter_mut().skip(from) {
                        said.text = escaped(&said.text);
                    }
                }
            }
        }
        // One attribute may be named twice, and is one text.
        found.sort_by_key(|said| said.start);
        found.dedup_by_key(|said| said.start);
        found
    }

    /// Where each chain of calls starts that has Filament translate what it is
    /// given: `->label('Name')->translateLabel()`.
    fn translated(&self) -> BTreeSet<usize> {
        let calls = self.facts.calls.iter();
        let calls = calls.filter(|call| {
            call.kind == CallKind::Method && call.name.as_deref() == Some("translateLabel")
        });
        calls.map(|call| call.at.start).collect()
    }

    /// Whether a preset that holds in `holds` does in this file.
    fn holds(&self, holds: In) -> bool {
        let php = matches!(self.language, Language::Php | Language::Blade);
        match holds {
            In::Any => true,
            In::Script => matches!(self.language, Language::Script(_)),
            In::Php => php,
            In::Importing(start) => {
                let mut imports = self.facts.imports.iter();
                let named = |path: &str| path.trim_start_matches('\\').starts_with(start);
                php && imports.any(|import| named(&import.path))
            }
        }
    }
}

/// Whether `directed` is about this check: it names no rule, or this one.
fn names_ours(directed: &Directed) -> bool {
    let rules = &directed.directive.rules;
    rules.is_empty() || rules.iter().any(|rule| rule == RULE)
}

/// What `shower` shows of what `call` is given, where it shows any.
fn handed<'c>(call: &'c Call, shower: &Shower) -> Option<&'c Value> {
    let given = |slot: Slot| {
        let mut arguments = call.arguments.iter();
        let given = match slot {
            Slot::At(place) => arguments.nth(place),
            Slot::Named(name) => arguments.find(|given| given.name.as_deref() == Some(name)),
        };
        given
            .filter(|given| !given.spread)
            .map(|given| &given.value)
    };
    if let Some((slot, says)) = shower.when {
        given(slot)
            .and_then(text)
            .filter(|said| says.contains(said))?;
    }
    match &shower.callee {
        Callee::Element { attribute, .. } => {
            let mut arguments = call.arguments.iter();
            let given = arguments.find(|given| given.name.as_ref() == Some(attribute));
            given.map(|given| &given.value)
        }
        _ => given(shower.text),
    }
}

/// Adds the texts `value` may be to `found`: itself, each of those one of
/// which is there, and each a list holds.
fn texts(value: &Value, found: &mut Vec<Said>) {
    match &value.kind {
        Kind::Text(text) => found.push(Said::of(&value.at, false, &put(text))),
        Kind::Joined(values) => {
            let parts = values.iter().map(|value| match &value.kind {
                Kind::Text(text) => put(text),
                _ => PUT.to_string(),
            });
            found.push(Said::of(&value.at, false, &parts.collect::<String>()));
        }
        Kind::Choice(values) => values.iter().for_each(|value| texts(value, found)),
        Kind::Array(elements) => {
            let elements = elements.iter();
            elements.for_each(|element| texts(&element.value, found));
        }
        _ => {}
    }
}

/// What `text` says, with `…` for each value put into it.
fn put(text: &Text) -> String {
    let pieces = text.pieces.iter().map(|piece| match piece {
        Piece::Text(text) => text.clone(),
        _ => PUT.to_string(),
    });
    pieces.collect()
}

/// What `written` says once HTML reads it.
fn escaped(written: &str) -> String {
    let said = html::unescape(written);
    let words: Vec<&str> = said.split_whitespace().collect();
    words.join(" ")
}
