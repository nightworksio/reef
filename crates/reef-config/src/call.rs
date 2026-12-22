//! What code calls to look a key up, as `[[scan.call]]` names it.

use std::fmt;
use std::str::FromStr;

use serde::de::{self, Deserialize, Deserializer, Visitor};

/// Something code calls with a key, written as the code writes it:
///
/// | Written | Is |
/// |---|---|
/// | `__`, `$t`, `@lang` | a function, or a directive of Blade |
/// | `Lang::get` | a function of a class |
/// | `i18n.t`, `*.t` | a method of an object of that name, or of any |
/// | `t!` | a macro |
/// | `<Trans i18nKey>`, `<* v-t>` | an attribute of an element, or of any |
///
/// A name is compared without what leads to it: `\Lang` is `Lang`,
/// `rust_i18n::t!` is `t!` and `$this->translator` is `translator`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Callee {
    /// A function.
    Function(String),
    /// A function of a class.
    Static {
        /// The class.
        class: String,
        /// The function.
        name: String,
    },
    /// A method of an object.
    Method {
        /// The object's name, or `None` for any object.
        on: Option<String>,
        /// The method.
        name: String,
    },
    /// A macro, without its `!`.
    Macro(String),
    /// An attribute of an element, which holds the key.
    Element {
        /// The element, or `None` for any element.
        name: Option<String>,
        /// The attribute.
        attribute: String,
    },
}

impl Callee {
    /// What it is when it is written `text`.
    fn parse(text: &str) -> Option<Self> {
        if let Some(inside) = text
            .strip_prefix('<')
            .and_then(|text| text.strip_suffix('>'))
        {
            let mut words = inside.split_whitespace();
            let (Some(element), Some(attribute), None) = (words.next(), words.next(), words.next())
            else {
                return None;
            };
            return Some(Self::Element {
                name: any(element).ok()?,
                attribute: named(attribute)?,
            });
        }
        if let Some(name) = text.strip_suffix('!') {
            return Some(Self::Macro(named(name)?));
        }
        if let Some((class, name)) = text.rsplit_once("::") {
            return Some(Self::Static {
                class: named(class)?,
                name: named(name)?,
            });
        }
        // The last of `->` and `.` is the one before the method.
        let arrow = text.rfind("->").map(|at| (at, 2));
        let dot = text.rfind('.').map(|at| (at, 1));
        let method = arrow
            .max(dot)
            .and_then(|(at, length)| Some((text.get(..at)?, text.get(at + length..)?)));
        if let Some((on, name)) = method {
            let name = named(name)?;
            if on == "*" {
                return Some(Self::Method { on: None, name });
            }
            // What it is called on may be a path: `$this->translator`.
            let path = on.split("->").flat_map(|part| part.split('.'));
            path.map(named).collect::<Option<Vec<_>>>()?;
            return Some(Self::Method {
                on: Some(on.to_owned()),
                name,
            });
        }
        // A directive of Blade starts with `@`, and nothing else does.
        let directive = text.strip_prefix('@');
        named(directive.unwrap_or(text)).map(|_| Self::Function(text.to_owned()))
    }
}

/// `text` as a name, if it is one.
fn named(text: &str) -> Option<String> {
    let mut characters = text.chars();
    let first = characters.next()?;
    let part =
        |character: char| character.is_alphanumeric() || matches!(character, '_' | '$' | '-');
    (part(first) && characters.all(part)).then(|| text.to_owned())
}

/// `text` as a name, or `None` for `*`, which is any name. Fails when it is
/// neither.
fn any(text: &str) -> Result<Option<String>, ()> {
    if text == "*" {
        return Ok(None);
    }
    named(text).map(Some).ok_or(())
}

impl FromStr for Callee {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        Self::parse(text).ok_or_else(|| format!("`{text}` is not something code calls"))
    }
}

impl fmt::Display for Callee {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let or_any = |name: &Option<String>| name.clone().unwrap_or_else(|| "*".to_owned());
        match self {
            Self::Function(name) => f.write_str(name),
            Self::Static { class, name } => write!(f, "{class}::{name}"),
            Self::Method { on, name } => write!(f, "{}.{name}", or_any(on)),
            Self::Macro(name) => write!(f, "{name}!"),
            Self::Element { name, attribute } => write!(f, "<{} {attribute}>", or_any(name)),
        }
    }
}

/// Read by a visitor, so that a mistake is placed where it is written.
impl<'de> Deserialize<'de> for Callee {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(CalleeVisitor)
    }
}

struct CalleeVisitor;

impl Visitor<'_> for CalleeVisitor {
    type Value = Callee;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a function such as `__`, a static call such as `Lang::get`, a method such as \
             `i18n.t`, a macro such as `t!`, or an element and its attribute such as \
             `<Trans i18nKey>`",
        )
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Callee, E> {
        Callee::parse(text).ok_or_else(|| {
            let expected: &dyn de::Expected = &self;
            E::custom(format!(
                "`{text}` is not something code calls, expected {expected}"
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn callee(text: &str) -> Callee {
        text.parse().unwrap()
    }

    #[test]
    fn each_way_of_writing_is_read_and_written_back() {
        for text in [
            "__",
            "$t",
            "@lang",
            "Lang::get",
            "i18n.t",
            "*.t",
            "t!",
            "<Trans i18nKey>",
            "<* v-t>",
            "<i18n-t keypath>",
        ] {
            assert_eq!(callee(text).to_string(), text);
        }
        assert_eq!(
            callee("$this->translator"),
            Callee::Method {
                on: Some("$this".to_owned()),
                name: "translator".to_owned()
            }
        );
        assert_eq!(
            callee("$this->translator.get"),
            Callee::Method {
                on: Some("$this->translator".to_owned()),
                name: "get".to_owned()
            }
        );
        assert_eq!(
            callee("<* v-t>"),
            Callee::Element {
                name: None,
                attribute: "v-t".to_owned()
            }
        );
    }

    #[test]
    fn what_is_no_name_is_refused() {
        for text in [
            "",
            "a b",
            "<Trans>",
            "<Trans a b>",
            "<Trans *>",
            "!",
            "::get",
            "Lang::",
            ".t",
            "*",
            "t(",
            "a.@b",
            "@",
            "@@a",
        ] {
            assert_eq!(
                text.parse::<Callee>(),
                Err(format!("`{text}` is not something code calls")),
                "{text}"
            );
        }
    }
}
