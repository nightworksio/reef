//! Reads reef.toml: validation, presets and the checks `reef doctor` runs over it.

#![forbid(unsafe_code)]

mod call;
mod config;
mod doctor;
mod file;
mod init;
mod layers;
mod providers;
mod read;
mod workflow;

pub use call::Callee;
pub use config::{
    Authority, Budget, Call, Check, Checks, Config, Context, ContextPreset, Engine, EngineContext,
    Framework, GlossaryUse, Hardcoded, IgnorePreset, Layer, Limits, PerLocale, PerRequest,
    Proposer, Provider, Scan, Service, Settings, Severity, SignIn, States, Truth,
};
pub use doctor::check;
pub use init::{Init, init};
pub use layers::{Asked, Feature, asked, served};
pub use read::{is_reserved, read};
pub use reef_model::{Errors, Mistake};
pub use workflow::{Transition, Workflow};
