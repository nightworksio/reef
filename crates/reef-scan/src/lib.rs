//! Finds which keys the code uses.
//!
//! Code is read through `lunarlight-facts`: PHP for Laravel, TypeScript,
//! JavaScript and components of Vue for vue-i18n and i18next, and Rust. A
//! Blade template is HTML with PHP in some places, and Reef finds those
//! places for the PHP reader. Nothing here reads a file: the caller walks the
//! project and hands each file's text to [`scan`], and [`Settings::skips`]
//! says which directories need no walk.
//!
//! ```
//! use reef_config::{Framework, Scan};
//! use reef_model::Key;
//! use reef_scan::{Index, Keys, Settings, Written};
//!
//! let settings = Settings::of(&[Framework::Laravel, Framework::Blade], &Scan::default());
//! let mut index = Index::new(&settings);
//! let view = "<h1>{{ __('cart.title') }}</h1>\n@lang('cart.' . $step)";
//! let found = reef_scan::scan(&settings, "resources/views/cart.blade.php", view).unwrap();
//! assert_eq!(found.usages[0].key, Written::Literal("cart.title".to_owned()));
//! assert_eq!(found.usages[1].key.pattern().to_string(), "cart.*");
//! index.add("resources/views/cart.blade.php", found);
//!
//! let keys: Keys = ["cart.title", "cart.pay", "home.title"].map(Key::new).into_iter().collect();
//! let unused: Vec<&str> = index.unused(&keys).iter().map(|key| key.as_str()).collect();
//! assert_eq!(unused, ["home.title"]);
//! ```
//!
//! # What is found
//!
//! A [`Usage`] is a call that takes a key, with where it is, what it is in,
//! the names of the values it passes, and the key: written out, a
//! [`Pattern`] where the code builds it (`'errors.' . $code` is `errors.*`,
//! `` `menu.${item}` `` is `menu.*`), or unknown. Each framework has its
//! calls (see [`Settings`]), and `[[scan.call]]` adds more.
//!
//! [`Index`] holds the usages of a project and matches them with the keys of
//! its catalogs, for the checks of unused and missing keys.

#![forbid(unsafe_code)]

mod blade;
mod glob;
mod i18next;
mod index;
mod pattern;
mod read;
mod script;
mod settings;
mod sfc;
mod usage;

use lunarlight_facts::{php, rust};

pub use index::{Index, Keys};
/// Where something is in a file: its bytes, line and column.
pub use lunarlight_facts::Location;
pub use pattern::Pattern;
use read::{Reader, Source};
pub use settings::{Language, Settings};
pub use usage::{Confidence, Mention, Problem, Scanned, Usage, Written};

/// What code at `path`, whose text is `text`, uses: `None` where the file
/// is ignored, or is in no language of a framework the project uses.
#[must_use]
pub fn scan(settings: &Settings, path: &str, text: &str) -> Option<Scanned> {
    let language = settings.language(path)?;
    if let Language::Script(dialect) = language {
        return Some(script::read(settings, path, text, dialect));
    }
    let mut reader = Reader::new(path, text, settings.calls(language.frameworks()));
    if language == Language::Blade {
        reader.component = blade::view(path);
        blade::read(&mut reader, text);
    } else {
        let facts = if language == Language::Php {
            php::read(text)
        } else {
            let facts = rust::read(text);
            // The parser keeps every source it read until it is told.
            rust::proc_macro2::extra::invalidate_current_thread_spans();
            facts
        };
        reader.read(&Source::whole(text, &facts));
    }
    Some(reader.found)
}
