//! The `<i18n>` blocks of a component of Vue: messages the component keeps
//! for itself.
//!
//! `lunarlight-facts` says where a component's blocks are, and reads its
//! scripts and template. This reads the messages of its `<i18n>` blocks.
//!
//! A block holds JSON, with a language at the top unless its `locale`
//! attribute names one. YAML, and messages in another file (`src`), are not
//! read, and say so.

use lunarlight_facts::script::{self, Block};
use serde_json::Value;

use crate::read::Reader;

/// Keeps the keys of the `<i18n>` blocks of the component `text`.
pub(crate) fn read(reader: &mut Reader<'_>, text: &str) {
    let blocks = script::blocks(text);
    for block in blocks.iter().filter(|block| block.name == "i18n") {
        // One that closes itself holds nothing.
        if block.inside.start == block.at.end {
            continue;
        }
        match keys(block, block.inside.text(text).unwrap_or_default()) {
            Ok(keys) => reader.found.local.extend(keys),
            Err(why) => reader.problem(block.inside, "i18n-block", why),
        }
    }
}

/// The keys of `block`, whose messages are `inside`.
fn keys(block: &Block, inside: &str) -> Result<Vec<String>, String> {
    let has = |name: &str| block.attributes.iter().any(|(named, _)| named == name);
    if has("src") {
        return Err("the messages are in another file, which is not read".to_owned());
    }
    match block
        .attribute("lang")
        .and_then(|language| language.value())
    {
        None | Some("json" | "json5") => {}
        Some(language) => return Err(format!("the messages are in {language}, which is not read")),
    }
    let messages: Value = serde_json::from_str(inside).map_err(|error| error.to_string())?;
    let mut keys = Vec::new();
    match messages {
        Value::Object(locales) if !has("locale") => {
            for messages in locales.values() {
                flatten(messages, "", &mut keys);
            }
        }
        messages => flatten(&messages, "", &mut keys),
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
