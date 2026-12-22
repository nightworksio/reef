//! What Laravel's two formats share: a text whose plurals are parted by `|`.
//!
//! `trans_choice` cuts a text at each `|`. A part that starts with a count,
//! `{0}` or `[2,*]`, is shown for the counts it names, without the space around
//! it. Any other part is shown by its place, for the plural that Laravel gives
//! that place in the language. That is where [`categories`] come from.

use reef_model::{Locale, Message, Syntax, Variant, When};

/// The characters PHP's `trim` takes off, as Laravel does after a count.
const SPACE: [char; 6] = [' ', '\t', '\n', '\r', '\0', '\u{b}'];

/// The message a Laravel text is: one text, or a variant for each part of it.
///
/// A text in another syntax than plain keeps its `|`, for that syntax has its
/// own plurals.
pub(crate) fn message(syntax: Syntax, locale: &Locale, text: &str) -> Message {
    if syntax != Syntax::Plain || !text.contains('|') {
        return Message::new(syntax, text);
    }
    let categories = categories(locale);
    let variants = text.split('|').enumerate().map(|(at, part)| {
        let part = Part::of(part);
        let when = part.when.unwrap_or_else(|| plural(categories, at));
        Variant {
            when: vec![when],
            text: part.text.to_owned(),
        }
    });
    Message {
        syntax,
        variants: variants.collect(),
    }
}

/// The text that is `message`, as Laravel writes it. Where `old` is the text
/// it replaces, each part keeps the count and the space it was written with.
///
/// # Errors
///
/// Why Laravel cannot hold the message.
pub(crate) fn written(
    locale: &Locale,
    message: &Message,
    old: Option<&str>,
) -> Result<String, String> {
    let variants = message.variants.as_slice();
    if let [variant] = variants
        && variant.when.is_empty()
    {
        return whole(variant, message.syntax);
    }
    if message.syntax != Syntax::Plain {
        return Err("a text in this syntax keeps its variants in itself".to_owned());
    }
    if variants.len() < 2 {
        return Err("Laravel shows one text always, or one of several".to_owned());
    }
    let old: Vec<Part<'_>> =
        old.map_or_else(Vec::new, |old| old.split('|').map(Part::of).collect());
    let categories = categories(locale);
    let mut parts = Vec::new();
    for (at, variant) in variants.iter().enumerate() {
        let [when] = variant.when.as_slice() else {
            return Err("Laravel gives a text one condition".to_owned());
        };
        if variant.text.contains('|') {
            return Err(PIPE.to_owned());
        }
        let was = old.get(at).filter(|part| part.when.as_ref() == Some(when));
        let part = match when {
            When::Count { from, to } => {
                if variant.text.trim_matches(SPACE) != variant.text {
                    return Err("Laravel takes the space off a text after a count".to_owned());
                }
                let (count, after) = was.map_or_else(
                    || (count(*from, *to), ""),
                    |was| (was.count.to_owned(), was.after),
                );
                format!("{count}{}{after}", variant.text)
            }
            When::Plural(category) => {
                let expected = categories.get(at).copied().unwrap_or(OTHER);
                if category != expected {
                    return Err(format!(
                        "Laravel picks a plural by its place, and place {} is for `{expected}` \
                         in {locale}, not `{category}`",
                        at + 1
                    ));
                }
                if Part::of(&variant.text).when.is_some() {
                    return Err(
                        "a plural cannot start with what Laravel reads as a count".to_owned()
                    );
                }
                variant.text.clone()
            }
            _ => return Err("Laravel has plurals and counts, and no other variants".to_owned()),
        };
        parts.push(part);
    }
    Ok(parts.join("|"))
}

/// Why a text cannot hold a `|`.
const PIPE: &str = "a `|` parts the plurals of a Laravel text";

/// The text of a message without variants.
fn whole(variant: &Variant, syntax: Syntax) -> Result<String, String> {
    if syntax == Syntax::Plain && variant.text.contains('|') {
        return Err(PIPE.to_owned());
    }
    Ok(variant.text.clone())
}

/// A count as Laravel writes it, with a space after it: `{0} ` or `[2,*] `.
fn count(from: Option<i64>, to: Option<i64>) -> String {
    let end = |end: Option<i64>| end.map_or_else(|| "*".to_owned(), |end| end.to_string());
    match (from, to) {
        (Some(from), Some(to)) if from == to => format!("{{{from}}} "),
        _ => format!("[{},{}] ", end(from), end(to)),
    }
}

/// The plural of the part at `at`. Laravel never shows a part beyond the
/// last plural, which is taken as one more `other`.
fn plural(categories: &[&str], at: usize) -> When {
    When::Plural(categories.get(at).copied().unwrap_or(OTHER).to_owned())
}

/// The plural of every count that has no other.
const OTHER: &str = "other";

/// One part of a text, between two `|`.
struct Part<'t> {
    /// Its count, as it is written, with the space after it.
    count: &'t str,
    /// The counts it is shown for, where it names them.
    when: Option<When>,
    /// What is shown.
    text: &'t str,
    /// The space after a text with a count, which is not shown.
    after: &'t str,
}

impl<'t> Part<'t> {
    /// Reads a part as Laravel's `MessageSelector` does.
    fn of(part: &'t str) -> Self {
        let plain = Self {
            count: "",
            when: None,
            text: part,
            after: "",
        };
        let Some((count, rest)) = Self::counted(part) else {
            return plain;
        };
        let Some(when) = Self::counts(count) else {
            return plain;
        };
        let text = rest.trim_start_matches(SPACE);
        let shown = text.trim_end_matches(SPACE);
        let written = part.len() - text.len();
        Self {
            count: part.get(..written).unwrap_or_default(),
            when: Some(when),
            text: shown,
            after: text.get(shown.len()..).unwrap_or_default(),
        }
    }

    /// What is between the brackets a part starts with, and what is after
    /// them: `^[\{\[]([^\[\]\{\}]*)[\}\]](.*)`.
    fn counted(part: &str) -> Option<(&str, &str)> {
        let inside = part.strip_prefix(['{', '['])?;
        let end = inside.find(['[', ']', '{', '}'])?;
        let (count, rest) = inside.split_at(end);
        Some((count, rest.strip_prefix(['}', ']'])?))
    }

    /// The counts `{0}`, `[1,5]` or `[2,*]` name.
    fn counts(count: &str) -> Option<When> {
        let end = |end: &str| match end {
            "*" => Some(None),
            end => end.parse().ok().map(Some),
        };
        let (from, to) = if let Some((from, to)) = count.split_once(',') {
            (end(from)?, end(to)?)
        } else {
            let only = count.parse().ok()?;
            (Some(only), Some(only))
        };
        Some(When::Count { from, to })
    }
}

/// The plurals Laravel gives each place of a text in `locale`, as its
/// `MessageSelector::getPluralIndex` counts them, named as CLDR names them.
/// A language Laravel does not know shows the first part always.
pub(crate) fn categories(locale: &Locale) -> &'static [&'static str] {
    const ONE: &[&str] = &["one", "other"];
    const SLAVIC: &[&str] = &["one", "few", "many"];
    const FEW: &[&str] = &["one", "few", "other"];
    match locale.language().unwrap_or_default() {
        "af" | "am" | "bg" | "bh" | "bn" | "ca" | "da" | "de" | "el" | "en" | "eo" | "es"
        | "et" | "eu" | "fa" | "fi" | "fil" | "fo" | "fr" | "fur" | "fy" | "gl" | "gu" | "gun"
        | "ha" | "he" | "hi" | "hu" | "hy" | "is" | "it" | "ku" | "lb" | "ln" | "mg" | "mk"
        | "ml" | "mn" | "mr" | "nah" | "nb" | "ne" | "nl" | "nn" | "no" | "nso" | "oc" | "om"
        | "or" | "pa" | "pap" | "ps" | "pt" | "so" | "sq" | "sv" | "sw" | "ta" | "te" | "ti"
        | "tk" | "ur" | "wa" | "zu" => ONE,
        "be" | "pl" | "ru" | "uk" => SLAVIC,
        "bs" | "cs" | "hr" | "lt" | "ro" | "sh" | "sk" | "sr" => FEW,
        "ga" => &["one", "two", "other"],
        "sl" => &["one", "two", "few", "other"],
        "mt" => &["one", "few", "many", "other"],
        "lv" => &["zero", "one", "other"],
        "cy" => &["one", "two", "many", "other"],
        "ar" => &["zero", "one", "two", "few", "many", "other"],
        _ => &[OTHER],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One language for each of the ways Laravel counts in.
    #[test]
    fn each_place_of_a_text_has_the_plural_laravel_gives_it() {
        for (locale, expected) in [
            ("nl", "one other"),
            ("pt-BR", "one other"),
            ("uk", "one few many"),
            ("cs", "one few other"),
            ("ro", "one few other"),
            ("ga", "one two other"),
            ("sl", "one two few other"),
            ("mt", "one few many other"),
            ("lv", "zero one other"),
            ("cy", "one two many other"),
            ("ar", "zero one two few many other"),
            ("ja", "other"),
        ] {
            let locale = locale.parse().expect("it is a tag");
            assert_eq!(categories(&locale).join(" "), expected, "{locale}");
        }
    }
}
