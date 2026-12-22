//! The types every other crate speaks: projects, catalogs, keys, messages and their states.

#![forbid(unsafe_code)]

mod catalog;
mod context;
mod fingerprint;
mod key;
mod listing;
mod message;
mod mistake;
mod project;
mod spelling;
mod states;

pub use catalog::{Catalog, Entry};
pub use context::{ContextLevel, Usage};
pub use fingerprint::{Fingerprint, NotFingerprint};
pub use key::{Key, Role, State};
pub use listing::Listing;
/// A language, as a BCP 47 tag.
pub use lunarlight_locale::Tag as Locale;
pub use message::{Message, Syntax, Variant, When};
pub use mistake::{Errors, Mistake};
pub use project::{CatalogFiles, FormatId, Project, module_namespace};
pub use spelling::spelled;
pub use states::StateMap;
