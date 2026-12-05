//! A message, and its variants.

use serde::Deserialize;

/// The text of one message in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// How its texts are written.
    pub syntax: Syntax,
    /// Its texts, in the catalog's order. A message without plurals or selects
    /// has one, which always applies.
    ///
    /// Only what the catalog keeps apart is a variant here: `<plurals>` in
    /// Android, `_one` and `_other` keys in i18next. The plurals inside an ICU
    /// or MessageFormat 2 text stay in that text.
    pub variants: Vec<Variant>,
}

impl Message {
    /// A message with one text.
    #[must_use]
    pub fn new(syntax: Syntax, text: impl Into<String>) -> Self {
        Self {
            syntax,
            variants: vec![Variant {
                when: Vec::new(),
                text: text.into(),
            }],
        }
    }
}

/// One text of a message, and when it is the one to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    /// What must all hold. Empty for a text that always applies.
    pub when: Vec<When>,
    /// The text, unescaped, with its placeholders as the app writes them.
    pub text: String,
}

/// One condition of a variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    /// The count is in this CLDR plural category: `one`, `few`, `other`.
    Plural(String),
    /// The position is in this CLDR ordinal category, as in "1st" and "2nd".
    Ordinal(String),
    /// The count is in this range, both ends included. An absent end is open:
    /// Laravel's `{0}` is from 0 to 0, and its `[2,*]` is from 2.
    Count {
        /// The lowest count.
        from: Option<i64>,
        /// The highest count.
        to: Option<i64>,
    },
    /// Something else has this value: i18next's `context` is `male`, or the
    /// `device` of a String Catalog is `iphone`.
    Is {
        /// What is looked at.
        what: String,
        /// The value it has.
        value: String,
    },
}

/// How a message's text is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Syntax {
    /// As the catalog's own format writes it.
    Plain,
    /// ICU MessageFormat 1.
    Icu,
    /// Unicode MessageFormat 2.
    Mf2,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_with_one_text_always_shows_it() {
        let message = Message::new(Syntax::Icu, "Hello {name}");
        assert_eq!(message.syntax, Syntax::Icu);
        assert_eq!(
            message.variants,
            [Variant {
                when: vec![],
                text: "Hello {name}".to_owned()
            }]
        );
    }
}
