//! `[pseudo]`: the test language, and its presets.

use reef_config::Pseudo;
use reef_model::FormatId;

use crate::{LEAST, config};

/// The test language of a project in `source` and `locales`, with `more` after
/// them.
fn pseudo(source: &str, more: &str) -> Pseudo {
    let project = format!("[project]\nsource = \"{source}\"\nlocales = [\"uk\"]\n");
    config(&(project + more)).pseudo
}

/// How the text `Save it` is written with `more` in `[pseudo]`.
fn written(more: &str) -> String {
    let pseudo = pseudo("en", &format!("[pseudo]\n{more}\n"));
    pseudo.writes.laravel("Save it").unwrap()
}

fn mistakes(text: &str) -> Vec<String> {
    let errors = reef_config::read("reef.toml", text).unwrap_err();
    let mistakes = errors.mistakes.iter();
    mistakes
        .map(|mistake| format!("{}: {}; {}", mistake.line, mistake.what, mistake.fix))
        .collect()
}

#[test]
fn the_preset_is_the_source_in_the_region_of_nobody() {
    let of = |source: &str| pseudo(source, "").locale.to_string();
    assert_eq!(of("en"), "en-XA");
    assert_eq!(of("en-GB"), "en-XA");
    assert_eq!(of("nl"), "nl-XA");
    assert_eq!(of("sr-Latn-RS"), "sr-Latn-XA");
}

#[test]
fn every_format_an_app_shows_a_file_of_is_written() {
    let formats = config(LEAST).pseudo.formats;
    assert_eq!(formats.len(), 11);
    for none in [
        FormatId::Xcstrings,
        FormatId::Strings,
        FormatId::Stringsdict,
        FormatId::Fastlane,
    ] {
        assert!(!formats.contains(&none), "{none:?}");
    }
}

#[test]
fn what_pseudo_sets_is_as_it_is_and_the_rest_is_the_presets() {
    assert_eq!(written(""), "[Šáṽé íţ~~~]");
    assert_eq!(written("preset = \"accented\""), "Šáṽé íţ");
    assert_eq!(written("preset = \"bracketed\""), "[Save it]");
    assert_eq!(written("accents = false"), "[Save it~~~]");
    assert_eq!(written("longer = 100"), "[Šáṽé íţ~~~~~~]");
    assert_eq!(written("brackets = [\"⟦\", \"⟧\"]"), "⟦Šáṽé íţ~~~⟧");
    assert_eq!(
        written("preset = \"bracketed\"\nlonger = 50\nbrackets = [\"\", \"\"]"),
        "Save it~~~"
    );
    let set = "[pseudo]\nlocale = \"en-XB\"\nformats = [\"po\"]\n";
    let set = pseudo("en", set);
    assert_eq!(set.locale.to_string(), "en-XB");
    assert_eq!(set.formats, [FormatId::Po]);
}

#[test]
fn the_test_language_is_none_of_the_projects() {
    let text = "[project]\nsource = \"en\"\nlocales = [\"nl\", \"en-xa\"]\n";
    assert_eq!(
        mistakes(text),
        [
            "3: `en-XA` is the test language `reef pseudo` writes, and no translation; remove it; \
          where it is a language of yours, give the test language another tag, with `locale` in \
          `[pseudo]`"
        ]
    );
    // With another tag, it is a language as any.
    let other = format!("{text}[pseudo]\nlocale = \"en-XB\"\n");
    assert_eq!(config(&other).project.locales.len(), 2);
    let source = "[project]\nsource = \"en\"\n[pseudo]\nlocale = \"en\"\n";
    assert_eq!(
        mistakes(source),
        [
            "4: `en` is the source, which `reef pseudo` would write over; write a tag the project \
          does not use, such as `en-XA`"
        ]
    );
}

#[test]
fn a_mistake_says_what_to_write() {
    let one = |line: &str| {
        let text = format!("[project]\nsource = \"en\"\n[pseudo]\n{line}\n");
        mistakes(&text).join("\n")
    };
    assert_eq!(
        one("preset = \"long\""),
        "4: there is no preset `long`; write `expanded`, `accented` or `bracketed`"
    );
    assert_eq!(
        one("longer = 201"),
        "4: the text is lengthened by 200 in 100 at most; write how much longer in percent, as \
         `longer = 40`"
    );
    assert_eq!(
        one("brackets = [\"{\", \"}\"]"),
        "4: a bracket holds no control character and none of {}#'\\|.<>:; write what goes before \
         and after a text, as `[\"[\", \"]\"]`"
    );
    assert_eq!(
        one("formats = [\"po\", \"xcstrings\"]"),
        "4: no test language is written in `xcstrings`; remove it"
    );
}
