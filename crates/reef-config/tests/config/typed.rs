//! `[typed]`: what `reef typed` writes, and its presets.

use std::fmt::Write as _;

use reef_config::{Framework, TypedLanguage};
use reef_model::FormatId;

use crate::{LEAST, config};

/// A project with catalogs in `formats`, and `more` after them.
fn project(formats: &[&str], more: &str) -> String {
    let mut text = "[project]\nsource = \"en\"\n".to_owned();
    for format in formats {
        write!(
            text,
            "[[catalog]]\nformat = \"{format}\"\npath = \"{format}/{{locale}}.x\"\n"
        )
        .unwrap();
    }
    text + more
}

fn mistakes(text: &str) -> Vec<String> {
    reef_config::read("reef.toml", text).map_or_else(
        |errors| {
            errors
                .mistakes
                .iter()
                .map(|mistake| format!("{}: {}; {}", mistake.line, mistake.what, mistake.fix))
                .collect()
        },
        |_| Vec::new(),
    )
}

#[test]
fn each_language_whose_catalogs_the_project_has_is_written() {
    let typed = config(LEAST).typed;
    assert_eq!(typed.languages, [TypedLanguage::Php]);
    assert_eq!(typed.php.out, "app/Lang/Keys.php");
    assert_eq!(typed.php.stub, "stubs/reef.stub");
    assert_eq!(typed.php.class, "App\\Lang\\Keys");
    assert_eq!(
        typed.php.formats,
        [FormatId::LaravelPhp, FormatId::LaravelJson]
    );
    assert_eq!(typed.ts.out, "types/reef.d.ts");
    assert_eq!(typed.ts.namespace, "translation");
    assert_eq!(
        typed.ts.formats,
        [FormatId::I18next, FormatId::VueI18n, FormatId::IcuJson]
    );
    // Without its catalogs, no library is augmented.
    assert_eq!(typed.ts.frameworks, []);
    assert_eq!(typed.rust.out, "src/keys.rs");
    assert!(!typed.rust.formats.contains(&FormatId::Markdown));
    assert!(typed.rust.formats.contains(&FormatId::Po));

    let typed = config(&project(&["vue-i18n", "i18next", "po"], "")).typed;
    assert_eq!(typed.languages, [TypedLanguage::Ts]);
    assert_eq!(
        typed.ts.frameworks,
        [Framework::VueI18n, Framework::I18next]
    );
    let typed = config(&project(&["icu-json"], "")).typed;
    assert_eq!(typed.languages, [TypedLanguage::Ts]);
    assert_eq!(typed.ts.frameworks, []);
    // Nothing is written of a project whose catalogs no language has a
    // shape for, but where it is asked for.
    assert_eq!(config(&project(&["po"], "")).typed.languages, []);
}

#[test]
fn what_typed_sets_is_written_and_nothing_else() {
    let text = project(
        &["vue-i18n", "laravel-php"],
        "[typed.rust]\nout = \"crates/app/src/keys.rs\"\nformats = [\"po\"]\n\
         [typed.ts]\nframeworks = [\"i18next\"]\nnamespace = \"common\"\nformats = [\"i18next\"]\n",
    );
    let typed = config(&text).typed;
    assert_eq!(typed.languages, [TypedLanguage::Ts, TypedLanguage::Rust]);
    assert_eq!(typed.rust.out, "crates/app/src/keys.rs");
    assert_eq!(typed.rust.formats, [FormatId::Po]);
    assert_eq!(typed.ts.frameworks, [Framework::I18next]);
    assert_eq!(typed.ts.namespace, "common");
    assert_eq!(typed.ts.formats, [FormatId::I18next]);
}

#[test]
fn a_class_is_where_laravel_loads_it_from() {
    let php = |more: &str| config(&project(&["laravel-php"], more)).typed.php;
    let named = php("[typed.php]\nclass = '\\App\\I18n\\Messages'\n");
    assert_eq!(named.class, "App\\I18n\\Messages");
    assert_eq!(named.out, "app/I18n/Messages.php");
    let named = php("[typed.php]\nclass = 'Acme\\Keys'\nstub = \"phpstan/keys.stub\"\n");
    assert_eq!(named.out, "Acme/Keys.php");
    assert_eq!(named.stub, "phpstan/keys.stub");
    let named = php("[typed.php]\nclass = '_App\\My_Keys2'\n");
    assert_eq!(named.class, "_App\\My_Keys2");
    let named = php("[typed.php]\nout = \"src/Keys.php\"\n");
    assert_eq!(
        (named.out.as_str(), named.class.as_str()),
        ("src/Keys.php", "App\\Lang\\Keys")
    );
}

#[test]
fn what_cannot_be_written_is_named_where_it_is() {
    let found = mistakes(&project(
        &["laravel-php"],
        "[typed.ts]\nframeworks = [\"laravel\", \"vue-i18n\"]\nnamespace = \"a:b\"\n\
         out = \"types/\"\nformats = [\"markdown\", \"i18next\"]\n\
         [typed.php]\nclass = '2fa\\Keys'\nstub = \"../stub\"\n\
         [typed.rust]\nout = \"\"\n",
    ));
    assert_eq!(
        found,
        [
            "7: `laravel` has no types a `.d.ts` augments; write `vue-i18n` or `i18next`",
            "8: `a:b` is no namespace of i18next; write the one i18next's `defaultNS` is, such \
             as `translation`",
            "9: `types/` is no file; write the file's path",
            "10: the keys of `markdown` are places in a file, which code does not look up; \
             remove it",
            "12: `2fa\\Keys` is no name of a PHP class; write the class with its namespace, as \
             `class = 'App\\Lang\\Keys'`",
            "13: the path leads out of the project; write it from the directory `reef.toml` is in",
            "15: `` is no file; write the file's path",
        ]
    );
    assert_eq!(
        mistakes(&project(
            &[],
            "[typed.ts]\nnamespace = \"\"\nout = \"a/*.d.ts\"\n"
        )),
        [
            "4: `` is no namespace of i18next; write the one i18next's `defaultNS` is, such as \
             `translation`",
            "5: `a/*.d.ts` is no file; write the file's path",
        ]
    );
    assert_eq!(
        mistakes(&project(&[], "[typed.go]\n")).len(),
        1,
        "a language Reef does not write is refused"
    );
}

#[test]
fn a_language_is_named_as_reef_toml_names_it() {
    for language in TypedLanguage::ALL {
        assert_eq!(TypedLanguage::named(language.name()), Some(language));
    }
    assert_eq!(TypedLanguage::named("go"), None);
}

#[test]
fn a_class_s_name_holds_letters_digits_and_underscores_alone() {
    for class in ["App\\My-Keys", "App\\Kéys", "App\\", "App Keys"] {
        let more = format!("[typed.php]\nclass = '{class}'\n");
        let found = mistakes(&project(&["laravel-php"], &more));
        let what = format!("7: `{class}` is no name of a PHP class; ");
        assert!(found.len() == 1 && found[0].starts_with(&what), "{found:?}");
    }
}
