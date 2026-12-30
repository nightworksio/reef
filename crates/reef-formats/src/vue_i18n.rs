//! `vue-i18n`: messages by name, with their plural forms between pipes.

use reef_model::{Catalog, Locale, Message, Syntax, Variant, When};

use crate::{Change, Error, File, Format, Order, icu_json};

/// vue-i18n's JSON, nested or flat.
///
/// Keys are named as in [`icu_json`]. In its own syntax, `car | cars` is a
/// message with two forms: the first for one, the second for any other count.
/// With three, the first is for none. A linked message, `@:key`, is text.
///
/// With `syntax = "icu"` or `"mf2"`, vue-i18n is given a compiler for that
/// syntax, and a pipe is a pipe.
pub(crate) struct VueI18n;

/// The counts of each form, by how many forms there are, as vue-i18n's own
/// rule chooses them. It has no rule for more than three, which a project
/// sets for its languages, so such a text is one.
const COUNTS: [&[Option<i64>]; 2] = [&[Some(1), None], &[Some(0), Some(1), None]];

impl Format for VueI18n {
    fn read(&self, file: &File<'_>) -> Result<Vec<Catalog>, Error> {
        icu_json::read(file, message)
    }

    fn empty(&self, _: &Locale, _: &Locale) -> String {
        "{}\n".to_owned()
    }

    fn write_in(
        &self,
        file: &File<'_>,
        changes: &[Change],
        order: Order<'_>,
    ) -> Result<String, Error> {
        icu_json::write(file, changes, order, text)
    }
}

/// The message a text is.
fn message(syntax: Syntax, text: &str) -> Message {
    let forms = forms(text);
    match (syntax, counts(forms.len())) {
        (Syntax::Plain, Some(counts)) => Message {
            syntax,
            variants: forms
                .iter()
                .zip(counts.iter())
                .map(|(form, count)| Variant {
                    when: when(*count),
                    text: form.text.to_owned(),
                })
                .collect(),
        },
        _ => Message::new(syntax, text),
    }
}

/// What a form's count says.
fn when(count: Option<i64>) -> Vec<When> {
    count
        .map(|count| When::Count {
            from: Some(count),
            to: Some(count),
        })
        .into_iter()
        .collect()
}

/// The text a message is, with the space around the pipes of `now` where it
/// has as many forms.
fn text(message: &Message, now: Option<&str>) -> Result<String, &'static str> {
    let variants = message.variants.as_slice();
    let plain = message.syntax == Syntax::Plain;
    if let [variant] = variants
        && variant.when.is_empty()
    {
        return if plain && counts(forms(&variant.text).len()).is_some() {
            Err(r"a `|` in it would make it plural forms; write `\|`")
        } else {
            Ok(variant.text.clone())
        };
    }
    if !plain {
        return Err("an ICU or MessageFormat 2 message keeps its variants in its text");
    }
    let fits = counts(variants.len()).is_some_and(|counts| {
        let whens = counts.iter().map(|count| when(*count));
        whens.eq(variants.iter().map(|variant| variant.when.clone()))
    });
    if !fits {
        return Err("vue-i18n's forms are for one and any other count, or none, one and more");
    }
    if variants
        .iter()
        .any(|variant| forms(&variant.text).len() > 1)
    {
        return Err(r"a `|` in a form would make it two; write `\|`");
    }
    // vue-i18n passes over the space beside a pipe, and keeps the rest.
    let last = variants.len() - 1;
    let texts = variants.iter().enumerate().map(|(at, variant)| {
        let text = variant.text.as_str();
        let text = if at == 0 {
            text
        } else {
            text.trim_start_matches(SPACE)
        };
        if at == last {
            text
        } else {
            text.trim_end_matches(SPACE)
        }
    });
    let old = now.map(forms).filter(|old| old.len() == variants.len());
    let text: Vec<String> = match old {
        Some(old) => {
            let texts = old.iter().zip(texts);
            let texts = texts.map(|(form, text)| format!("{}{text}{}", form.before, form.after));
            return Ok(texts.collect::<Vec<_>>().join("|"));
        }
        None => texts.map(str::to_owned).collect(),
    };
    Ok(text.join(" | "))
}

/// What vue-i18n passes over around a pipe.
const SPACE: [char; 2] = [' ', '\n'];

/// The counts of the forms of a text with `forms` of them.
fn counts(forms: usize) -> Option<&'static [Option<i64>]> {
    COUNTS.iter().find(|counts| counts.len() == forms).copied()
}

/// One form of a text, and the space beside the pipes around it.
struct Form<'t> {
    before: &'t str,
    text: &'t str,
    after: &'t str,
}

/// The forms of a text, between the pipes outside its `{…}` that no `\`
/// escapes.
fn forms(text: &str) -> Vec<Form<'_>> {
    let mut pipes = Vec::new();
    let (mut braces, mut quoted, mut escaped) = (0_usize, false, false);
    for (at, character) in text.char_indices() {
        match character {
            _ if escaped => escaped = false,
            '\\' if braces == 0 => escaped = true,
            '\'' if braces > 0 => quoted = !quoted,
            '{' if !quoted => braces += 1,
            '}' if !quoted => braces = braces.saturating_sub(1),
            '|' if braces == 0 => pipes.push(at),
            _ => {}
        }
    }
    let starts = std::iter::once(0).chain(pipes.iter().map(|at| at + 1));
    let ends = pipes.iter().copied().chain([text.len()]);
    let last = pipes.len();
    starts
        .zip(ends)
        .enumerate()
        .map(|(at, (start, end))| {
            let form = text.get(start..end).unwrap_or_default();
            let inner = if at == 0 {
                form
            } else {
                form.trim_start_matches(SPACE)
            };
            let inner = if at == last {
                inner
            } else {
                inner.trim_end_matches(SPACE)
            };
            let before = form.len() - form.trim_start_matches(SPACE).len();
            let before = if at == 0 { 0 } else { before };
            Form {
                before: form.get(..before).unwrap_or_default(),
                text: inner,
                after: form.get(before + inner.len()..).unwrap_or_default(),
            }
        })
        .collect()
}
