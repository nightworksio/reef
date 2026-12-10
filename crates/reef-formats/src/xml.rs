//! What the formats written in XML share, which `lunarlight-xml` reads with
//! where in the text each part is: the root of Android's resources and Apple's
//! property lists, and its errors as a format's own.
//!
//! No entity but XML's own five is read, and no document type, so reading a
//! file never makes it larger than it is or fetches anything.

use lunarlight_xml::{Doctype, Element, Options, Unwritable};

use crate::Error;

/// The most elements within each other, the root and an element written
/// `<a/>` each counting as one. Letting go of the tree, and reading a string's
/// text from it, go one call deeper for each.
const DEEPEST: usize = 128;

/// The element that is the whole of `text`.
///
/// A document type is refused, unless `doctype` is [`Doctype::Named`] and it
/// only names its definition, as a property list's does. Then it is passed
/// over and never fetched.
///
/// # Errors
///
/// When the text is not XML, or asks for what is not read.
pub(crate) fn root(text: &str, doctype: Doctype) -> Result<Element<'_>, Error> {
    let options = Options::new(DEEPEST).doctype(doctype);
    let document = lunarlight_xml::parse(text, options).map_err(wrong)?;
    Ok(document.into_root())
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_read_is_an_error_with_its_line() {
        let deep = "<a>".repeat(DEEPEST + 1);
        for (text, error) in [
            ("", "line 1: there is no element"),
            (
                "<a>\n<b></a>",
                "line 2: an end tag does not close the element that is open",
            ),
            (
                "<a>\n&nbsp;</a>",
                "line 2: an entity is not one of the five XML defines",
            ),
            ("<a>\n<b>", "line 2: the text ends with an element open"),
            (
                "<a/>\n<b/>",
                "line 2: there is an element after the root element",
            ),
            (deep.as_str(), "line 1: elements are nested deeper than 128"),
        ] {
            let found = root(text, Doctype::Named).expect_err(text).to_string();
            assert_eq!(found, error, "{text}");
        }
    }

    #[test]
    fn a_document_type_is_read_only_where_it_only_names_itself() {
        let plist = "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"x.dtd\">\n<plist/>";
        let read = root(plist, Doctype::Named).expect("it is a property list");
        assert_eq!(read.name(), "plist");
        let refused = root(plist, Doctype::Refused).expect_err("it has a document type");
        assert_eq!(refused.to_string(), "line 1: a document type is not read");
        let declares = "<!DOCTYPE a [\n<!ENTITY b \"c\">]>\n<a>&b;</a>";
        let refused = root(declares, Doctype::Named).expect_err("it declares an entity");
        assert_eq!(refused.to_string(), "line 1: a document type is not read");
    }
}
