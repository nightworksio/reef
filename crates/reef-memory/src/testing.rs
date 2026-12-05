//! What the tests share.

use jiff::Timestamp;
use lunarlight_testkit::FakeClock;
use reef_model::{Locale, Message, Syntax, Variant, When};

/// The instant `text`, in RFC 3339.
pub(crate) fn instant(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// A clock that stands still at `text`.
pub(crate) fn still(text: &str) -> FakeClock {
    FakeClock::at(instant(text))
}

pub(crate) fn locale(tag: &str) -> Locale {
    tag.parse().unwrap()
}

/// A plain message with one text.
pub(crate) fn plain(text: &str) -> Message {
    Message::new(Syntax::Plain, text)
}

/// A message with a text per plural category.
pub(crate) fn plurals(syntax: Syntax, texts: &[(&str, &str)]) -> Message {
    Message {
        syntax,
        variants: texts
            .iter()
            .map(|(category, text)| Variant {
                when: vec![When::Plural((*category).to_owned())],
                text: (*text).to_owned(),
            })
            .collect(),
    }
}
