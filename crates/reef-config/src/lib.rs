//! Reads reef.toml: validation, presets and the checks `reef doctor` runs over it.

#![forbid(unsafe_code)]

mod call;
mod config;
mod doctor;
mod error;
mod file;
mod init;
mod providers;
mod read;
mod workflow;

pub use call::Callee;
pub use config::{
    Budget, Call, Check, Checks, Config, Engine, Framework, Hardcoded, IgnorePreset, Layer,
    PerLocale, Proposer, Provider, Scan, Service, Severity, SignIn, Truth,
};
pub use doctor::check;
pub use error::{ConfigError, Errors};
pub use init::{Init, init};
pub use read::read;
pub use workflow::{Role, Transition, Workflow};
