//! Catalogs and the stored state, kept in step.

#![cfg(test)]

mod doctor;
mod export;
mod exports;
mod gather;
mod hybrid;
mod import;
mod ledger;
mod notes;
#[cfg(feature = "postgres")]
mod postgres;
mod properties;
mod publish;
mod queue;
mod rig;
mod sheets;
mod suite;
mod sync;
mod truth;
mod view;

use jiff::Timestamp;
use reef_model::{Key, Locale, Message, State, Syntax};
use reef_store::Held;
use reef_workflow::{By, Change, Sheet, Standing};

fn locale(tag: &str) -> Locale {
    tag.parse().expect("a language tag")
}

fn sheet(path: &str) -> Sheet {
    Sheet {
        path: path.to_owned(),
        locale: locale("nl"),
    }
}

/// A standing in `state`, moved by Ana at `second`.
fn standing(state: &str, second: i64) -> Standing {
    Standing {
        state: State::new(state),
        fingerprint: None,
        by: Some(By::Person("ana".to_owned())),
        author: None,
        text: None,
        at: Some(Timestamp::from_second(second).expect("a time")),
    }
}

fn change(key: &str, was: &[&Standing], now: Option<&Standing>) -> Change {
    Change {
        key: Key::new(key),
        was: was.iter().copied().cloned().collect(),
        now: now.cloned(),
    }
}

/// A plain message that says `text`.
fn held(text: &str) -> Held {
    Held {
        message: Message::new(Syntax::Plain, text),
        description: None,
    }
}
