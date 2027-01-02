//! Reads reef.toml: validation, presets and the checks `reef doctor` runs over it.

#![forbid(unsafe_code)]

mod call;
mod config;
mod doctor;
mod file;
mod init;
mod layers;
mod mcp;
mod providers;
mod pseudo;
mod read;
mod screenshots;
mod sign_in;
mod typed;
mod workflow;

pub use call::Callee;
pub use config::{
    Author, Authority, Backend, Budget, Call, Check, Checks, Config, Context, ContextPreset,
    Engine, EngineContext, Framework, GlossaryUse, Hardcoded, IgnorePreset, Layer, Limits,
    LoneWords, Member, Onto, Origin, Per, PerLocale, PerRequest, Proposer, Provider, Publish, Scan,
    Service, SessionDays, Settings, Severity, Shows, States, Store, Truth,
};
pub use doctor::check;
pub use init::{Init, init};
pub use layers::{Asked, Feature, asked, served};
pub use mcp::{Mcp, McpTool};
pub use pseudo::Pseudo;
pub use read::{is_reserved, read};
pub use reef_model::{Errors, Mistake};
pub use screenshots::Screenshots;
pub use sign_in::{ProviderAt, SignIn, SignInProvider};
pub use typed::{Typed, TypedLanguage, TypedPhp, TypedRust, TypedTs};
pub use workflow::{OpenTo, Transition, UnknownAuthor, Workflow};
