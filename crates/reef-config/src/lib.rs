//! Reads reef.toml: validation, presets and the checks `reef doctor` runs over it.

#![forbid(unsafe_code)]

mod config;
mod doctor;
mod error;
mod file;
mod init;
mod read;
mod workflow;

pub use config::{
    Authority, Budget, Check, Checks, Config, Context, ContextPreset, Engine, EngineContext,
    Framework, GlossaryUse, Hardcoded, Layer, Limits, PerLocale, PerRequest, Proposer, Provider,
    Service, Settings, Severity, SignIn, States, Truth,
};
pub use doctor::check;
pub use error::{ConfigError, Errors};
pub use init::init;
pub use read::read;
pub use workflow::{Transition, Workflow};
