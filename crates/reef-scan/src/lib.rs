//! Finds which keys the code uses, and which texts it shows without one.
//!
//! Code is read through `lunarlight-facts`: PHP and Blade for Laravel,
//! TypeScript, JavaScript and components of Vue for vue-i18n and i18next, and
//! Rust. Nothing here reads a file: the caller walks the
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
//! its catalogs, for the checks of unused and unknown keys.
//!
//! A [`Phrase`] is a text the code shows to a person past every translation:
//! the text of a page, an attribute that is read, or what is handed to a call
//! that shows it, by the settings of `[scan] hardcoded`.

#![forbid(unsafe_code)]

mod blade;
mod bound;
mod i18next;
mod index;
mod pattern;
mod phrases;
mod read;
mod script;
mod settings;
mod sfc;
mod shows;
mod source;
mod usage;

use lunarlight_facts::{blade as template, php, rust};

pub use index::{Index, Keys, Unknown};
/// Where something is in a file: its bytes, line and column.
pub use lunarlight_facts::Location;
pub use pattern::Pattern;
use read::Reader;
use reef_config::Config;
pub use settings::{Language, Settings};
pub use usage::{Confidence, Mention, Phrase, Problem, Scanned, Usage, Written};

/// The files of `paths` that a scan of the project reads: those within its
/// `roots`, in a language of a framework it uses, that no `ignore` passes
/// over.
pub fn read_in<'p>(
    config: &'p Config,
    settings: &'p Settings,
    paths: &'p [String],
) -> impl Iterator<Item = &'p String> {
    let inside = |path: &str| {
        config.project.roots.iter().any(|root| {
            let root = root.trim_start_matches("./").trim_end_matches('/');
            root.is_empty()
                || root == "."
                || path
                    .strip_prefix(root)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    let paths = paths.iter();
    paths.filter(move |path| inside(path) && settings.language(path).is_some())
}

/// What code at `path`, whose text is `text`, uses: `None` where the file
/// is ignored, or is in no language of a framework the project uses.
#[must_use]
pub fn scan(settings: &Settings, path: &str, text: &str) -> Option<Scanned> {
    let language = settings.language(path)?;
    if let Language::Script(dialect) = language {
        return Some(script::read(settings, path, text, dialect));
    }
    let mut reader = Reader::new(path, settings.calls(language.frameworks()));
    let facts = if language == Language::Blade {
        reader.component = blade::view(path);
        template::read(text)
    } else if language == Language::Php {
        php::read(text)
    } else {
        let facts = rust::read(text);
        // The parser keeps every source it read until it is told.
        rust::proc_macro2::extra::invalidate_current_thread_spans();
        facts
    };
    reader.read(text, &facts);
    reader.found.phrases = phrases::of(settings, path, language, text, &facts);
    Some(reader.found)
}
