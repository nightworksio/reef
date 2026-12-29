//! Gathering what a plan asks for, redacted as it is taken.

use std::collections::BTreeMap;

use lunarlight_messageformat as mf;
use lunarlight_messageformat::placeholder;
use lunarlight_redact::Redactor;
use reef_memory::Lookup;
use reef_model::{ContextLevel, Key, Locale, Message, Syntax, Usage, Variant, When};

use crate::clean::{CleanFile, Redaction};
use crate::fit::fit;
use crate::input::{Material, Subject};
use crate::keep::{kept, style as written_by};
use crate::payload::{
    Fit, Form, FormKind, Neighbour, Payload, Picture, Place, Placeholder, PlaceholderKind,
    Remembered, Rule, Shot, Snippet, Source, Style, Term, Text,
};
use crate::plan::Plan;

/// The payload for `subject` that `plan` asks for, from what `material` has,
/// with every text passed through `redactor`, and dropped to the request's
/// budget in the order of [`Part`](crate::Part).
///
/// The same arguments always give the same payload, to the byte.
#[must_use]
pub fn assemble(
    subject: &Subject<'_>,
    material: &Material<'_>,
    plan: &Plan,
    redactor: &Redactor,
) -> Payload {
    let mut redaction = Redaction::new(redactor);
    let mut payload = gathered(subject, material, plan, &mut redaction);
    payload.redactions = redaction.finish();
    fit(payload, plan)
}

fn gathered(
    subject: &Subject<'_>,
    material: &Material<'_>,
    plan: &Plan,
    redaction: &mut Redaction<'_>,
) -> Payload {
    let entry = subject.entry;
    let audience = plan.audience;
    let level = plan.level;
    let writes = written_by(subject.format, entry.message.syntax);
    let counted =
        reef_formats::plurals::categories(subject.format, entry.message.syntax, subject.target);
    let (message, forms) = source(&entry.message, writes, counted, subject.target, redaction);
    let mut payload = Payload {
        level,
        from: subject.catalog.locale.clone(),
        into: subject.target.clone(),
        message,
        key: None,
        file: None,
        description: None,
        max_length: None,
        forms: Vec::new(),
        glossary: Vec::new(),
        style: None,
        memory: Vec::new(),
        usages: Vec::new(),
        neighbours: Vec::new(),
        screenshot: None,
        fit: Fit {
            size: 0,
            request: plan.request,
            dropped: Vec::new(),
        },
        redactions: crate::clean::Redactions::default(),
    };
    if level < ContextLevel::Memory {
        return payload;
    }
    if audience.context() {
        payload.key = Some(redaction.clean(entry.key.as_str()));
        payload.description = entry
            .description
            .as_deref()
            .map(|description| redaction.clean(description));
    }
    if audience.glossary() {
        payload.glossary = terms(subject, material, redaction);
    }
    payload.style = style(material, plan, redaction);
    if audience.llm() {
        payload.file = Some(redaction.clean(&subject.catalog.path));
        payload.max_length = subject.max_length;
        payload.forms = forms
            .into_iter()
            .map(|form| Form {
                argument: form.argument.map(|argument| redaction.clean(&argument)),
                by: form.by,
                values: form
                    .values
                    .iter()
                    .map(|value| redaction.clean(value))
                    .collect(),
            })
            .collect();
        payload.memory = remembered(subject, material, plan, redaction);
    }
    if level < ContextLevel::Code {
        return payload;
    }
    let mut places = material
        .code
        .map(|code| code.usages(&entry.key))
        .unwrap_or_default();
    places.sort_by(|one, other| (&one.file, one.line).cmp(&(&other.file, other.line)));
    places.truncate(plan.usages);
    if audience.context() {
        payload.neighbours = neighbours(subject, material, &places, plan, redaction);
    }
    if !audience.llm() {
        return payload;
    }
    let mut files = BTreeMap::new();
    payload.usages = places
        .iter()
        .map(|usage| place(usage, material, plan, &mut files, redaction))
        .collect();
    if level == ContextLevel::Screenshots {
        let shot = material
            .screens
            .and_then(|screens| screens.screenshot(&entry.key, subject.target));
        payload.screenshot = shot.map(|shot| Shot {
            digest: redaction.clean(&shot.digest),
            media_type: redaction.clean(&shot.media_type),
            bytes: shot.bytes.map(Picture),
        });
    }
    payload
}

/// A form before it is redacted.
struct Choice {
    argument: Option<String>,
    by: FormKind,
    values: Vec<String>,
}

/// The message as it is sent, and its forms, which level 1 adds. Its plurals
/// are those `counted` names, where its format's library counts its own.
fn source(
    message: &Message,
    writes: Option<placeholder::Style>,
    counted: Option<&'static [&'static str]>,
    target: &Locale,
    redaction: &mut Redaction<'_>,
) -> (Source, Vec<Choice>) {
    let texts = texts(&message.variants, redaction, true);
    let mut placeholders: Vec<(String, PlaceholderKind, Vec<&'static str>)> = Vec::new();
    let mut forms: Vec<Choice> = Vec::new();
    for variant in &message.variants {
        for when in &variant.when {
            let (by, argument, value) = match when {
                When::Plural(category) => (FormKind::Plural, None, category.clone()),
                When::Ordinal(category) => (FormKind::Ordinal, None, category.clone()),
                When::Count { .. } => (FormKind::Count, None, condition(when)),
                When::Is { what, value } => (FormKind::Select, Some(what.clone()), value.clone()),
            };
            chosen(&mut forms, argument, by, value);
        }
        let parsed = parse(&variant.text, message.syntax);
        let arguments = parsed.as_ref().map(mf::Message::arguments);
        if let Some(parsed) = &parsed {
            selects(parsed.pattern(), parsed.declarations(), &mut forms);
        }
        for (range, kind) in kept(&variant.text, message.syntax, writes) {
            let written = variant.text.get(range).unwrap_or_default();
            if placeholders.iter().any(|(known, ..)| known == written) {
                continue;
            }
            let takes = arguments
                .iter()
                .flatten()
                .filter(|argument| argument.name == written)
                .flat_map(|argument| argument.kinds.iter().map(|kind| kind.name()))
                .collect();
            placeholders.push((written.to_owned(), kind, takes));
        }
    }
    let categories = |by: FormKind, rules: mf::PluralRules| -> Vec<&'static str> {
        if forms.iter().any(|form| form.by == by) {
            rules
                .categories()
                .map(|(category, _)| category.name())
                .collect()
        } else {
            Vec::new()
        }
    };
    let plurals = match counted {
        Some(counted) if forms.iter().any(|form| form.by == FormKind::Plural) => counted.to_vec(),
        _ => categories(FormKind::Plural, mf::PluralRules::cardinal(target)),
    };
    let ordinals = categories(FormKind::Ordinal, mf::PluralRules::ordinal(target));
    let placeholders = placeholders
        .into_iter()
        .map(|(written, kind, takes)| Placeholder {
            written: redaction.message(&written),
            kind,
            takes,
        })
        .collect();
    let source = Source {
        syntax: message.syntax,
        writes,
        texts,
        placeholders,
        plurals,
        ordinals,
    };
    (source, forms)
}

/// `text` read as ICU or `MessageFormat` 2, when it is one and reads.
fn parse(text: &str, syntax: Syntax) -> Option<mf::Message> {
    let syntax = match syntax {
        Syntax::Plain => return None,
        Syntax::Icu => mf::Syntax::One,
        Syntax::Mf2 => mf::Syntax::Two,
    };
    mf::Message::parse(text, syntax).ok()
}

/// Adds the forms of the selects in `pattern`, and of those within them. A
/// selector of `MessageFormat` 2 is a variable, whose function its
/// declaration names.
fn selects(pattern: &[mf::Part], declared: &[mf::Declaration], forms: &mut Vec<Choice>) {
    for part in pattern {
        let mf::Part::Select(select) = part else {
            continue;
        };
        for (index, selector) in select.selectors.iter().enumerate() {
            let argument = selector.operand.as_ref().map(|operand| match operand {
                mf::Operand::Variable(name) | mf::Operand::Literal(name) => name.clone(),
            });
            let declaration = declared
                .iter()
                .find(|declaration| Some(&declaration.name) == argument.as_ref());
            let function = selector.function.as_ref().or_else(|| {
                declaration.and_then(|declaration| declaration.value.function.as_ref())
            });
            let by = function.map_or(FormKind::Select, |function| {
                let option = |value: &str| {
                    function.options.iter().any(|option| {
                        option.name == "select"
                            && option.value == mf::Operand::Literal(value.to_owned())
                    })
                };
                match function.name.as_str() {
                    "string" => FormKind::Select,
                    _ if option("ordinal") => FormKind::Ordinal,
                    _ if option("exact") => FormKind::Count,
                    _ => FormKind::Plural,
                }
            });
            for variant in &select.variants {
                let value = match variant.keys.get(index) {
                    Some(mf::Key::Literal(value)) => value.clone(),
                    _ => "other".to_owned(),
                };
                chosen(forms, argument.clone(), by, value);
            }
        }
        for variant in &select.variants {
            selects(&variant.pattern, declared, forms);
        }
    }
}

/// Adds that `argument` chooses `by` and has a text for `value`.
fn chosen(forms: &mut Vec<Choice>, argument: Option<String>, by: FormKind, value: String) {
    let known = forms
        .iter_mut()
        .find(|form| form.argument == argument && form.by == by);
    if let Some(form) = known {
        if !form.values.contains(&value) {
            form.values.push(value);
        }
    } else {
        forms.push(Choice {
            argument,
            by,
            values: vec![value],
        });
    }
}

/// The texts of `variants`, each with its conditions.
fn texts(variants: &[Variant], redaction: &mut Redaction<'_>, message: bool) -> Vec<Text> {
    variants
        .iter()
        .map(|variant| {
            let conditions: Vec<String> = variant.when.iter().map(condition).collect();
            // A condition that lost something is none of the message's, so a
            // translation could not be kept under it.
            let mut clean = |text: &str| {
                if message {
                    redaction.message(text)
                } else {
                    redaction.clean(text)
                }
            };
            Text {
                when: (!conditions.is_empty()).then(|| clean(&conditions.join("&"))),
                text: clean(&variant.text),
            }
        })
        .collect()
}

/// One condition, written short.
fn condition(when: &When) -> String {
    let end = |end: &Option<i64>| end.map_or_else(|| "*".to_owned(), |end| end.to_string());
    match when {
        When::Plural(category) => category.clone(),
        When::Ordinal(category) => format!("ordinal:{category}"),
        When::Count { from, to } if from.is_some() && from == to => format!("={}", end(from)),
        When::Count { from, to } => format!("{}..{}", end(from), end(to)),
        When::Is { what, value } => format!("{what}={value}"),
    }
}

/// The glossary's terms in the message, once each, in the order they are
/// first found.
fn terms(
    subject: &Subject<'_>,
    material: &Material<'_>,
    redaction: &mut Redaction<'_>,
) -> Vec<Term> {
    let Some(glossary) = material.glossary else {
        return Vec::new();
    };
    let mut found: Vec<Term> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for variant in &subject.entry.message.variants {
        for hit in glossary.hits(&variant.text, subject.target) {
            if seen.contains(&hit.term.source.as_str()) {
                continue;
            }
            seen.push(&hit.term.source);
            let translation = hit.translation;
            found.push(Term {
                source: redaction.clean(&hit.term.source),
                required: translation
                    .and_then(|it| it.required.as_ref())
                    .map(|text| redaction.clean(text)),
                keep: hit.term.keep,
                forbidden: translation
                    .map(|it| {
                        it.forbidden
                            .iter()
                            .map(|word| redaction.clean(word))
                            .collect()
                    })
                    .unwrap_or_default(),
                note: hit.term.note.as_ref().map(|note| redaction.clean(note)),
                locale_note: translation
                    .and_then(|it| it.note.as_ref())
                    .map(|note| redaction.clean(note)),
            });
        }
    }
    found
}

/// What the style guide says, as far as the audience takes it.
fn style(material: &Material<'_>, plan: &Plan, redaction: &mut Redaction<'_>) -> Option<Style> {
    let guide = material.style?;
    let audience = plan.audience;
    if !audience.formality() {
        return None;
    }
    let mut style = Style {
        formality: guide.formality,
        tone: None,
        rules: Vec::new(),
        guidance: None,
    };
    if audience.llm() {
        style.tone = guide.tone.as_deref().map(|tone| redaction.clean(tone));
        style.rules = guide
            .rules
            .iter()
            .map(|rule| Rule {
                avoid: redaction.clean(&rule.avoid),
                prefer: rule.prefer.as_deref().map(|text| redaction.clean(text)),
                note: rule.note.as_deref().map(|text| redaction.clean(text)),
            })
            .collect();
        let guidance = guide.guidance.trim();
        style.guidance = (!guidance.is_empty()).then(|| redaction.clean(guidance));
    }
    Some(style)
}

/// The memory's suggestions, best first.
fn remembered(
    subject: &Subject<'_>,
    material: &Material<'_>,
    plan: &Plan,
    redaction: &mut Redaction<'_>,
) -> Vec<Remembered> {
    let Some(memory) = material.memory else {
        return Vec::new();
    };
    let options = Lookup {
        limit: plan.suggestions,
        ..Lookup::default()
    };
    let suggestions = memory.lookup(&subject.entry.message, &options);
    suggestions
        .iter()
        .map(|suggestion| Remembered {
            score: suggestion.score.percent,
            source: texts(&suggestion.unit.source.variants, redaction, false),
            translation: texts(&suggestion.text.variants, redaction, false),
        })
        .collect()
}

/// A usage, with the code around it. The code is cut from its file after
/// the whole file was redacted, once for every usage in it, in `files`.
fn place(
    usage: &Usage,
    material: &Material<'_>,
    plan: &Plan,
    files: &mut BTreeMap<String, Option<CleanFile>>,
    redaction: &mut Redaction<'_>,
) -> Place {
    let from = usage.line.saturating_sub(plan.lines).max(1);
    let to = usage.line.saturating_add(plan.lines);
    let snippet = match material.code {
        Some(code) if plan.lines > 0 => files
            .entry(usage.file.clone())
            .or_insert_with(|| code.text(&usage.file).map(|text| redaction.file(&text)))
            .as_ref()
            .and_then(|file| file.window(from, to)),
        _ => None,
    };
    Place {
        file: redaction.clean(&usage.file),
        line: usage.line,
        call: redaction.clean(&usage.call),
        component: usage
            .component
            .as_deref()
            .map(|component| redaction.clean(component)),
        variables: usage
            .variables
            .iter()
            .map(|variable| redaction.clean(variable))
            .collect(),
        snippet: snippet.map(|(from, code)| Snippet { from, code }),
    }
}

/// The messages beside it: first those the same files use, then those near
/// it in its catalog, the nearest first and the one after before the one
/// before.
fn neighbours(
    subject: &Subject<'_>,
    material: &Material<'_>,
    places: &[Usage],
    plan: &Plan,
    redaction: &mut Redaction<'_>,
) -> Vec<Neighbour> {
    let own = &subject.entry.key;
    let entries = &subject.catalog.entries;
    let mut keys: Vec<Key> = Vec::new();
    if let Some(code) = material.code {
        for usage in places {
            keys.extend(code.keys_in(&usage.file));
        }
    }
    if let Some(at) = entries.iter().position(|entry| entry.key == *own) {
        for distance in 1..entries.len() {
            let after = entries.get(at + distance);
            let before = at.checked_sub(distance).and_then(|at| entries.get(at));
            keys.extend(
                after
                    .into_iter()
                    .chain(before)
                    .map(|entry| entry.key.clone()),
            );
        }
    }
    let first = |catalog: &reef_model::Catalog, key: &Key| {
        let entry = catalog.entries.iter().find(|entry| entry.key == *key)?;
        entry
            .message
            .variants
            .first()
            .map(|variant| variant.text.clone())
    };
    let mut found: Vec<Neighbour> = Vec::new();
    let mut seen: Vec<&Key> = vec![own];
    for key in &keys {
        if found.len() == plan.neighbours {
            break;
        }
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let Some(source) = first(subject.catalog, key) else {
            continue;
        };
        let translation = subject
            .translations
            .and_then(|translations| first(translations, key));
        found.push(Neighbour {
            key: redaction.clean(key.as_str()),
            source: redaction.clean(&source),
            translation: translation.map(|text| redaction.clean(&text)),
        });
    }
    found
}
