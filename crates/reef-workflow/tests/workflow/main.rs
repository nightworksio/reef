//! A translation, held to its workflow.

#![cfg(test)]

mod doctor;
mod flow;
mod ledger;
mod properties;
mod reconcile;
mod settle;
mod settled;
mod ship;
mod sidecar;
mod sidecars;
mod tables;

use jiff::Timestamp;
use reef_config::Config;
use reef_model::{Entry, Fingerprint, Key, Locale, Message, Role, Syntax};
use reef_workflow::Actor;

/// The least a project writes, translated into Dutch and German.
const LEAST: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\", \"de\"]\n";

fn config(more: &str) -> Config {
    reef_config::read("reef.toml", &format!("{LEAST}{more}"))
        .unwrap_or_else(|errors| panic!("{errors}"))
}

fn locale(tag: &str) -> Locale {
    tag.parse().expect("a language tag")
}

/// The fingerprint of a source message written `text`.
/// The text an engine or a person writes in these tests, as a record keeps
/// it.
fn text() -> Fingerprint {
    fingerprint("Bewaar")
}

fn fingerprint(text: &str) -> Fingerprint {
    Fingerprint::of(&Entry {
        key: Key::new("a"),
        message: Message::new(Syntax::Plain, text),
        description: None,
        state: None,
        references: Vec::new(),
    })
}

fn person(id: &str, roles: &[&str]) -> Actor {
    Actor::Person {
        id: id.to_owned(),
        roles: roles.iter().copied().map(Role::new).collect(),
    }
}

fn engine(id: &str) -> Actor {
    Actor::Engine(id.to_owned())
}

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).expect("a time")
}
