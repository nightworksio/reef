use reef_model::{FormatId, Message, Syntax};

use super::*;
use crate::text::tests::{checks, locale, plurals};

const GLOSSARY: &str = r#"
[[term]]
source = "Beatrax"
keep = true

[[term]]
source = "invoice"
locale.nl = { use = "factuur", forbid = ["rekening"] }
"#;

const FORMAL: &str = "+++\nformality = \"formal\"\n\n[markers]\nformal = [\"u\", \"uw\"]\n\
                      informal = [\"je\", \"jij\"]\n+++\n";

fn glossary() -> Glossary {
    Glossary::read("glossary.toml", GLOSSARY).unwrap()
}

fn style(text: &str) -> StyleGuide {
    StyleGuide::read(&locale("nl"), ".reef/style/nl.md", text).unwrap()
}

/// What `guides` find wrong with `texts`, translations into Dutch of a
/// message whose texts are `source`.
fn found(
    source: &Message,
    texts: &[(&str, &str)],
    guides: Guides<'_>,
    checks: &Checks,
) -> Vec<String> {
    let original = Original::of(source, FormatId::Po, &locale("nl"), None);
    let texts: Vec<Said> = texts
        .iter()
        .map(|(when, text)| Said::new(when, text))
        .collect();
    guided(&original, &texts, guides, checks)
        .iter()
        .map(ToString::to_string)
        .collect()
}

const NONE: [&str; 0] = [];

#[test]
fn a_term_is_translated_as_the_glossary_says_and_kept_where_it_is_kept() {
    let glossary = glossary();
    let guides = Guides {
        glossary: Some(&glossary),
        style: None,
    };
    let preset = checks("");
    let source = plurals("Your Beatrax invoice", "Every Beatrax invoice");
    assert_eq!(
        found(
            &source,
            &[
                ("one", "Je rekening van Beatrax"),
                ("other", "Elke factuur van BEATRAX")
            ],
            guides,
            &preset
        ),
        [
            "[one] `invoice` is translated as `factuur`, which is not here (glossary)",
            "[one] `rekening` is not written for `invoice` (glossary)",
        ]
    );
    let kept = Message::new(Syntax::Plain, "Beatrax");
    assert_eq!(
        found(&kept, &[("", "Beetrax")], guides, &preset),
        ["`Beatrax` is kept as it is, and is not here (glossary)"]
    );
    assert_eq!(
        found(&source, &[("one", "Je Beatrax-factuur")], guides, &preset),
        NONE
    );
    let off = checks("[checks]\nglossary = \"off\"\n");
    assert_eq!(found(&kept, &[("", "Beetrax")], guides, &off), NONE);
}

#[test]
fn the_reader_is_addressed_as_the_style_guide_says() {
    let formal = style(FORMAL);
    let guides = Guides {
        glossary: None,
        style: Some(&formal),
    };
    let source = Message::new(Syntax::Plain, "Save your changes");
    let problems = {
        let original = Original::of(&source, FormatId::Po, &locale("nl"), None);
        guided(
            &original,
            &[Said::new("", "Sla je wijzigingen op, Jij")],
            guides,
            &checks(""),
        )
    };
    let said: Vec<(Check, Severity, String)> = problems
        .iter()
        .map(|problem| (problem.check, problem.severity, problem.what.clone()))
        .collect();
    assert_eq!(
        said,
        [
            (
                Check::Formality,
                Severity::Warn,
                "`je` addresses the reader informally, and the style guide asks for it formally"
                    .to_owned()
            ),
            (
                Check::Formality,
                Severity::Warn,
                "`Jij` addresses the reader informally, and the style guide asks for it formally"
                    .to_owned()
            ),
        ]
    );
    let informal = style(&FORMAL.replace("\"formal\"\n\n", "\"informal\"\n\n"));
    let guides = Guides {
        glossary: None,
        style: Some(&informal),
    };
    assert_eq!(
        found(
            &source,
            &[("", "Sla uw wijzigingen op")],
            guides,
            &checks("")
        ),
        [
            "`uw` addresses the reader formally, and the style guide asks for it informally (formality)"
        ]
    );
    // Either way is a guide's preset, and no guide asks nothing.
    let any = style("We write as we speak.");
    let guides = Guides {
        glossary: None,
        style: Some(&any),
    };
    assert_eq!(
        found(
            &source,
            &[("", "Sla je wijzigingen op")],
            guides,
            &checks("")
        ),
        NONE
    );
    let none = Guides::default();
    assert_eq!(
        found(&source, &[("", "Sla je wijzigingen op")], none, &checks("")),
        NONE
    );
}

#[test]
fn a_text_is_no_more_than_so_many_times_as_long_as_its_source() {
    let none = Guides::default();
    let preset = checks("");
    let held = |source: &Message, length: usize, checks: &Checks, guides: Guides<'_>| {
        found(source, &[("", &"x".repeat(length))], guides, checks)
    };
    // 50 characters, which a translation may have 70 of.
    let source = Message::new(Syntax::Plain, "a".repeat(50));
    assert_eq!(held(&source, 70, &preset, none), NONE);
    assert_eq!(
        held(&source, 71, &preset, none),
        ["the text has 71 characters, more than 1.4 times the 50 of its source (length)"]
    );
    // A shorter source is not held to it, unless `[checks]` says so.
    let short = Message::new(Syntax::Plain, "a".repeat(49));
    assert_eq!(held(&short, 200, &preset, none), NONE);
    let wider = checks("[checks]\nlength = { max_ratio = 2.0, min_source = 4 }\n");
    assert_eq!(held(&short, 98, &wider, none), NONE);
    assert_eq!(
        held(&short, 99, &wider, none),
        ["the text has 99 characters, more than 2 times the 49 of its source (length)"]
    );
    let shortest = Message::new(Syntax::Plain, "abc");
    assert_eq!(held(&shortest, 99, &wider, none), NONE);
    // The style guide of the language says it before `[checks]` does.
    let guide = style("+++\nmax_ratio = 1.1\n+++\n");
    let guided = Guides {
        glossary: None,
        style: Some(&guide),
    };
    assert_eq!(held(&source, 55, &preset, guided), NONE);
    assert_eq!(
        held(&source, 56, &preset, guided),
        ["the text has 56 characters, more than 1.1 times the 50 of its source (length)"]
    );
    let off = checks("[checks]\nlength = \"off\"\n");
    assert_eq!(held(&source, 200, &off, none), NONE);
}

#[test]
fn a_text_for_a_condition_of_its_own_is_held_to_the_source_it_is_held_to() {
    let glossary = glossary();
    let guides = Guides {
        glossary: Some(&glossary),
        style: None,
    };
    let source = plurals("An invoice", "Every invoice");
    assert_eq!(
        found(&source, &[("few", "Rachunki")], guides, &checks("")),
        ["[few] `invoice` is translated as `factuur`, which is not here (glossary)"]
    );
}

#[test]
fn a_length_is_of_what_a_reader_sees() {
    // A family is seven code points and one character.
    let family = "👨\u{200d}👩\u{200d}👧\u{200d}👦";
    assert_eq!(too_long_for("ab", &family.repeat(3), 1.5, 1), None);
    let said = too_long_for("ab", &family.repeat(4), 1.5, 1);
    assert_eq!(
        said.as_deref(),
        Some("the text has 4 characters, more than 1.5 times the 2 of its source")
    );
}
