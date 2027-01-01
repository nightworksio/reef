//! `reef.toml`, as a project meets it.

#![cfg(test)]

mod doctor;
mod errors;
mod init;
mod layers;
mod mcp;
mod people;
mod pseudo;
mod screenshots;
mod sign_in;
mod states;
mod store;
mod typed;
mod values;
mod workflow;

use reef_config::Config;
use reef_model::Locale;

/// The least a project writes.
const LEAST: &str = r#"[project]
source = "en"
locales = ["nl", "de"]
[[catalog]]
format = "laravel-php"
path = "lang/{locale}/*.php"
"#;

fn config(text: &str) -> Config {
    reef_config::read("reef.toml", text).unwrap_or_else(|errors| panic!("{errors}"))
}

fn locale(tag: &str) -> Locale {
    tag.parse().expect("a language tag")
}
