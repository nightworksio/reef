//! Typed key accessors for TypeScript, PHP and Rust.
//!
//! `reef typed` reads the source catalogs ([`sources`]), says what each
//! message is given ([`Messages`]: its arguments by name, from its
//! placeholders as `lunarlight-messageformat` reads them, and the count that
//! chooses a plural), and writes that in the shape each framework expects:
//!
//! - [`typescript`]: a `.d.ts` that augments vue-i18n's `DefineLocaleMessage`
//!   and i18next's `CustomTypeOptions`, beside `ReefMessages`, each key's
//!   arguments.
//! - [`php`]: a class of constants, and a `PHPStan` stub that holds Laravel's
//!   `__()`, `trans()` and `trans_choice()` to them.
//! - [`rust`]: a module with a function for each key.
//!
//! Which keys there are and what they take is Reef's; the code is written with
//! `lunarlight-codegen`, which cases each name, keeps it clear of the words a
//! language reserves, writes each literal and each comment so that it says
//! exactly its text, and indents. A file is the same for the same catalogs,
//! byte for byte.

#![forbid(unsafe_code)]

mod messages;
mod names;
mod php;
mod rust;
mod sources;
mod typescript;

pub use messages::{Kind, Messages, Typed};
pub use names::Naming;
pub use php::{Php, php};
pub use rust::rust;
pub use sources::{Unreadable, sources};
pub use typescript::typescript;

/// What each file says first, so that a reader knows where a change belongs.
const HEADER: &str = "Written by `reef typed` from the source catalogs. Edit them, not this file.";
