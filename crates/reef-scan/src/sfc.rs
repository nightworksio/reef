//! The `<i18n>` blocks of a component of Vue: messages the component keeps
//! for itself.
//!
//! `lunarlight-facts` reads a component's scripts and template, and passes
//! over its other blocks without saying where they are. This finds the blocks
//! at the top of the file, as Vue's compiler does: a tag that is in no other.
//! A template is closed by the `</template>` that matches it, every other
//! block by the first tag that closes it.
//!
//! A block holds JSON, with a language at the top unless its `locale`
//! attribute names one. YAML, and messages in another file (`src`), are not
//! read, and say so.

use std::ops::Range;

use serde_json::Value;

use crate::read::Reader;

/// An `<i18n>` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Block<'t> {
    /// Its opening tag.
    tag: &'t str,
    /// What is between its tags.
    inside: Range<usize>,
}

/// Keeps the keys of the `<i18n>` blocks of the component `text`.
pub(crate) fn read(reader: &mut Reader<'_>, text: &str) {
    for block in blocks(text) {
        let inside = text.get(block.inside.clone()).unwrap_or_default();
        match keys(&block, inside) {
            Ok(keys) => reader.found.local.extend(keys),
            Err(why) => reader.problem(block.inside.start..block.inside.start, "i18n-block", why),
        }
    }
}

/// The keys of `block`, whose messages are `inside`.
fn keys(block: &Block<'_>, inside: &str) -> Result<Vec<String>, String> {
    if attribute(block.tag, "src").is_some() {
        return Err("the messages are in another file, which is not read".to_owned());
    }
    match attribute(block.tag, "lang") {
        None | Some("json" | "json5") => {}
        Some(language) => return Err(format!("the messages are in {language}, which is not read")),
    }
    let messages: Value = serde_json::from_str(inside).map_err(|error| error.to_string())?;
    let mut keys = Vec::new();
    match (attribute(block.tag, "locale"), messages) {
        (None, Value::Object(locales)) => {
            for messages in locales.values() {
                flatten(messages, "", &mut keys);
            }
        }
        (_, messages) => flatten(&messages, "", &mut keys),
    }
    Ok(keys)
}

/// The keys of the messages in `value`, each with `before` in front of it.
fn flatten(value: &Value, before: &str, keys: &mut Vec<String>) {
    match value {
        Value::Object(messages) => {
            for (name, value) in messages {
                flatten(value, &format!("{before}{name}."), keys);
            }
        }
        _ => keys.extend(before.strip_suffix('.').map(str::to_owned)),
    }
}

/// The value of the attribute `name` in the opening tag `tag`.
fn attribute<'t>(tag: &'t str, name: &str) -> Option<&'t str> {
    let mut rest = tag;
    loop {
        let at = rest.find(name)?;
        let before = rest.get(..at)?;
        let after = rest.get(at + name.len()..)?;
        rest = after;
        if !before.ends_with(char::is_whitespace) {
            continue;
        }
        let Some(value) = after.trim_start().strip_prefix('=') else {
            return Some("");
        };
        let value = value.trim_start();
        let quote = value
            .chars()
            .next()
            .filter(|quote| matches!(quote, '"' | '\''))?;
        let value = value.get(1..)?;
        return value.split(quote).next();
    }
}

/// The `<i18n>` blocks at the top of the component `text`.
pub(crate) fn blocks(text: &str) -> Vec<Block<'_>> {
    let mut blocks = Vec::new();
    let mut at = 0;
    while let Some(open) = text
        .get(at..)
        .and_then(|rest| rest.find('<'))
        .map(|found| at + found)
    {
        let rest = text.get(open..).unwrap_or_default();
        if rest.starts_with("<!--") {
            at = rest.find("-->").map_or(text.len(), |end| open + end + 3);
            continue;
        }
        let name_length = rest
            .get(1..)
            .unwrap_or_default()
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '-'));
        let name = name_length
            .and_then(|length| rest.get(1..=length))
            .unwrap_or_default();
        let tag_end = rest.find('>').map(|end| open + end + 1);
        let (false, Some(tag_end)) = (name.is_empty(), tag_end) else {
            at = open + 1;
            continue;
        };
        let tag = text.get(open..tag_end).unwrap_or_default();
        at = if tag.ends_with("/>") {
            tag_end
        } else if name == "template" {
            template_end(text, tag_end)
        } else {
            let close = text
                .get(tag_end..)
                .and_then(|rest| rest.find(&format!("</{name}")));
            let close = close.map_or(text.len(), |close| tag_end + close);
            if name == "i18n" {
                blocks.push(Block {
                    tag,
                    inside: tag_end..close,
                });
            }
            close + 1
        };
    }
    blocks
}

/// The byte after the `</template>` that closes the template whose inside
/// starts at `start`.
fn template_end(text: &str, start: usize) -> usize {
    let mut depth = 1_usize;
    let mut at = start;
    loop {
        let next = |needle: &str| {
            text.get(at..)
                .and_then(|rest| rest.find(needle))
                .map(|found| at + found)
        };
        match (next("<template"), next("</template")) {
            (Some(open), Some(close)) if open < close => {
                depth += 1;
                at = open + 1;
            }
            (_, Some(close)) => {
                depth -= 1;
                at = close + 1;
                if depth == 0 {
                    return at;
                }
            }
            (_, None) => return text.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attribute_is_found_by_its_name_alone() {
        let tag = "<i18n locale=\"en\" lang='json' data-src src>";
        assert_eq!(attribute(tag, "locale"), Some("en"));
        assert_eq!(attribute(tag, "lang"), Some("json"));
        assert_eq!(attribute(tag, "src"), Some(""));
        assert_eq!(attribute(tag, "global"), None);
        assert_eq!(attribute("<i18n lang=json>", "lang"), None);
    }
}
