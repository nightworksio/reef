//! What a translator or an engine is told about a message.

use serde::Deserialize;

use crate::Key;

/// How much a translator or an engine is told. Each level adds to the one
/// before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "u8")]
pub enum ContextLevel {
    /// The source text alone.
    Text,
    /// The glossary, the style guide and earlier translations.
    Memory,
    /// Where the code uses the message.
    Code,
    /// A screenshot of the message in the running app.
    Screenshots,
}

impl TryFrom<u8> for ContextLevel {
    type Error = String;

    fn try_from(level: u8) -> Result<Self, String> {
        match level {
            0 => Ok(Self::Text),
            1 => Ok(Self::Memory),
            2 => Ok(Self::Code),
            3 => Ok(Self::Screenshots),
            _ => Err(format!(
                "there is no context level {level}, expected 0, 1, 2 or 3"
            )),
        }
    }
}

/// One place in the code that uses a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    /// The key.
    pub key: Key,
    /// The file, from the project's root.
    pub file: String,
    /// The line, counted from one.
    pub line: u32,
    /// What is called, such as `__` or `$t`.
    pub call: String,
    /// The component or function the call is in.
    pub component: Option<String>,
    /// The names of the variables it passes.
    pub variables: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_a_number_from_0_to_3() {
        use ContextLevel::{Code, Memory, Screenshots, Text};
        assert_eq!(
            [0, 1, 2, 3].map(ContextLevel::try_from),
            [Ok(Text), Ok(Memory), Ok(Code), Ok(Screenshots)]
        );
        assert_eq!(
            ContextLevel::try_from(4),
            Err("there is no context level 4, expected 0, 1, 2 or 3".to_owned())
        );
    }
}
