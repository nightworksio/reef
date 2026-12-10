//! What the formats written in XML share: `lunarlight-xml`'s errors as a
//! format's own.

use lunarlight_xml::Unwritable;

use crate::Error;

/// Why a file is not XML that is read.
pub(crate) fn wrong(error: lunarlight_xml::Error) -> Error {
    Error::Syntax {
        line: error.line(),
        what: error.reason().to_string(),
    }
}

/// Why a text is refused that XML has no spelling for. Where in the text it
/// is, is left out: often only the part of a text that changed is written.
pub(crate) fn unwritable(error: Unwritable) -> String {
    let char = u32::from(error.char());
    format!("U+{char:04X} is a character XML cannot hold")
}
