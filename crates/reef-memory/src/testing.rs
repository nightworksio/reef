//! What the tests share.

use jiff::Timestamp;
use lunarlight_clock::Clock;
use reef_model::{Locale, Message, Syntax, Variant, When};

/// A clock that stands still. `lunarlight-testkit` has none yet.
pub(crate) struct Still(pub(crate) Timestamp);

impl Clock for Still {
    fn now(&self) -> Timestamp {
        self.0
    }
}

/// The instant `text`, in RFC 3339.
pub(crate) fn instant(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// A clock at `text`.
pub(crate) fn still(text: &str) -> Still {
    Still(instant(text))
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

#[test]
fn a_still_clock_tells_one_time() {
    let clock = still("2026-12-05T10:00:00Z");
    assert_eq!(clock.now(), clock.now());
}
