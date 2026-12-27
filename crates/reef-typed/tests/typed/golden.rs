//! Each file `reef typed` writes for the project, held to the one in
//! `tests/golden/` byte for byte, and read back by its language's grammar.
//! A change that is meant writes the file the failure shows in its place.

use lunarlight_facts::script::Dialect;
use reef_config::Framework;
use reef_typed::{php, rust, typescript};

use crate::{config, messages};

/// Holds `written` to `expected`, the golden file `name`.
fn golden(name: &str, expected: &str, written: &str) {
    assert!(
        expected == written,
        "{name} is not as it was; it is now:\n{written}"
    );
}

/// Whether `text` reads as TypeScript's declarations.
pub(crate) fn typescript_reads(text: &str) -> bool {
    let facts = lunarlight_facts::script::read(text, Dialect::Declarations);
    facts.errors.is_empty()
}

/// Whether `text` reads as PHP.
pub(crate) fn php_reads(text: &str) -> bool {
    lunarlight_facts::php::read(text).errors.is_empty()
}

/// Whether `text` reads as Rust.
pub(crate) fn rust_reads(text: &str) -> bool {
    lunarlight_facts::rust::read(text).errors.is_empty()
}

#[test]
fn typescript_augments_vue_i18n_and_i18next() {
    let settings = config().typed.ts;
    assert_eq!(
        settings.frameworks,
        [Framework::VueI18n, Framework::I18next]
    );
    let written = typescript(&messages(&settings.formats), &settings);
    assert!(typescript_reads(&written), "{written}");
    golden("reef.d.ts", include_str!("../golden/reef.d.ts"), &written);
}

#[test]
fn typescript_without_a_framework_has_only_the_arguments() {
    let mut settings = config().typed.ts;
    settings.frameworks.clear();
    let written = typescript(&messages(&settings.formats), &settings);
    assert!(typescript_reads(&written), "{written}");
    assert!(!written.contains("import"), "{written}");
    assert!(!written.contains("declare module"), "{written}");
    assert!(written.contains("export type ReefKey = keyof ReefMessages;"));
}

#[test]
fn php_has_a_constant_for_each_key_and_a_stub_for_phpstan() {
    let settings = config().typed.php;
    let written = php(&messages(&settings.formats), &settings).unwrap();
    assert!(php_reads(&written.class), "{}", written.class);
    assert!(php_reads(&written.stub), "{}", written.stub);
    golden(
        "Keys.php",
        include_str!("../golden/Keys.php"),
        &written.class,
    );
    golden(
        "reef.stub",
        include_str!("../golden/reef.stub"),
        &written.stub,
    );
}

#[test]
fn rust_has_a_function_for_each_key() {
    let settings = config().typed.rust;
    let written = rust(&messages(&settings.formats)).unwrap();
    assert!(rust_reads(&written), "{written}");
    golden("keys.rs", include_str!("../golden/keys.rs"), &written);
}
