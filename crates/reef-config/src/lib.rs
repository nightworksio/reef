//! Reads reef.toml: validation, presets and the checks `reef doctor` runs over it.

#![forbid(unsafe_code)]

mod config;
mod doctor;
mod error;
mod file;
mod init;
mod providers;
mod read;
mod workflow;

pub use config::{
    Budget, Check, Checks, Config, Engine, Framework, Hardcoded, Layer, PerLocale, Proposer,
    Provider, Service, Severity, SignIn, Truth,
};
pub use doctor::check;
pub use error::{ConfigError, Errors};
pub use init::{Init, init};
pub use read::read;
pub use workflow::{Role, Transition, Workflow};
