use super::*;
use crate::testing::locale;

const GLOSSARY: &str = r#"
case = "insensitive"

[[term]]
source = "Beatrax"
keep = true
note = "The product."

[[term]]
source = "invoice"
note = "What a customer pays."
locale.nl = "factuur"
locale.de = { use = "Rechnung", forbid = ["Faktura", "Abrechnung"], note = "Formal." }

[[term]]
source = "Beatrax invoice"
locale.nl = "Beatrax-factuur"

[[term]]
source = "Pro"
case = "sensitive"
keep = true
locale.nl = { forbid = ["Professioneel"] }
"#;

fn glossary() -> Glossary {
    Glossary::read("glossary.toml", GLOSSARY).unwrap()
}

#[test]
fn a_glossary_is_read_with_its_preset_and_each_term() {
    let glossary = glossary();
    assert_eq!(glossary.terms.len(), 4);
    let invoice = &glossary.terms[1];
    assert_eq!(invoice.case, Case::Insensitive);
    assert!(!invoice.keep);
    assert_eq!(
        invoice.locales.get(&locale("de")),
        Some(&Translation {
            required: Some("Rechnung".to_owned()),
            forbidden: vec!["Faktura".to_owned(), "Abrechnung".to_owned()],
            note: Some("Formal.".to_owned()),
        })
    );
    assert_eq!(glossary.terms[3].case, Case::Sensitive);
    assert_eq!(Glossary::read("glossary.toml", ""), Ok(Glossary::default()));
}

#[test]
fn the_terms_of_a_source_text_are_found_with_what_a_language_requires() {
    let glossary = glossary();
    let text = "Your Beatrax invoice, and an INVOICE for Beatrax Pro and pro.";
    let found = glossary.hits(text, &locale("nl"));
    let hits: Vec<(&str, Option<&str>)> = found
        .iter()
        .map(|hit| (&text[hit.range.clone()], hit.required()))
        .collect();
    assert_eq!(
        hits,
        [
            ("Beatrax invoice", Some("Beatrax-factuur")),
            ("INVOICE", Some("factuur")),
            ("Beatrax", Some("Beatrax")),
            ("Pro", Some("Pro")),
        ]
    );
    let french = glossary.hits("an invoice", &locale("fr"));
    assert_eq!((french[0].translation, french[0].required()), (None, None));
}

#[test]
fn forbidden_translations_are_found_in_a_translation() {
    let glossary = glossary();
    let found: Vec<(&str, &str)> = glossary
        .forbidden("Die Abrechnung, keine faktura.", &locale("de"))
        .iter()
        .map(|forbidden| (forbidden.term.source.as_str(), forbidden.word))
        .collect();
    assert_eq!(found, [("invoice", "Abrechnung"), ("invoice", "Faktura")]);
    assert_eq!(glossary.forbidden("professioneel", &locale("nl")).len(), 0);
    assert_eq!(glossary.forbidden("Professioneel", &locale("nl")).len(), 1);
}

#[test]
fn a_translation_lacks_what_the_glossary_requires_of_it() {
    let glossary = glossary();
    let source = "Your Beatrax invoice, an invoice for Beatrax Pro.";
    let lacking = |translation: &str, tag: &str| -> Vec<(String, Option<String>)> {
        glossary
            .lacking(source, translation, &locale(tag))
            .iter()
            .map(|hit| {
                let required = hit.required().map(str::to_owned);
                (source[hit.range.clone()].to_owned(), required)
            })
            .collect()
    };
    assert_eq!(
        lacking("Je Beatrax-rekening, een rekening voor Beatrax pro.", "nl"),
        [
            (
                "Beatrax invoice".to_owned(),
                Some("Beatrax-factuur".to_owned())
            ),
            ("invoice".to_owned(), Some("factuur".to_owned())),
            ("Pro".to_owned(), Some("Pro".to_owned())),
        ]
    );
    assert_eq!(
        lacking("Je beatrax-factuur, een FACTUUR voor Beatrax Pro.", "nl"),
        Vec::<(String, Option<String>)>::new()
    );
    // A language the glossary says nothing of is held to the terms kept alone.
    assert_eq!(
        lacking("Votre facture, une facture pour Pro.", "fr"),
        [("Beatrax".to_owned(), Some("Beatrax".to_owned()))]
    );
}

#[test]
fn a_mistake_names_its_line_and_the_fix() {
    let wrong = |text: &str| {
        let errors = Glossary::read("glossary.toml", text).unwrap_err();
        errors
            .mistakes
            .iter()
            .map(|mistake| {
                format!(
                    "{}:{} {}; {}",
                    mistake.line, mistake.column, mistake.what, mistake.fix
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        wrong("[[term]]\nsource = \"a\"\nkeep = \"yes\""),
        [
            "3:8 invalid type: string \"yes\", expected a boolean; write it as the glossary's example does"
        ]
    );
    assert_eq!(
        wrong("[[term]]\nsource = \" \"\n[[term]]\nsource = \"Pay\"\n[[term]]\nsource = \"pay\""),
        [
            "2:10 a term has no text; write the term in `source`",
            "6:10 `pay` is here twice; keep one of them",
        ]
    );
    assert_eq!(
        wrong("[[term]]\nsource = \"a\"\nlocale = { nl_NL = \"b\", xx-yy-zz-ww-vv-uu-tt-ss-rr-qq = \"c\" }"),
        [
            "3:10 `nl_NL` is no language: \"nl_NL\" cannot be where it is in a language tag; write `nl-NL`".to_owned(),
            "3:10 `xx-yy-zz-ww-vv-uu-tt-ss-rr-qq` is no language: \"zz\" cannot be where it is in a language tag; write a BCP 47 tag, such as `nl` or `pt-BR`".to_owned(),
        ]
    );
    assert_eq!(
        wrong("[[term]]\nsource = \"a\"\nlocale.nl = 3"),
        [
            "3:13 invalid type: integer `3`, expected the translation to use, or a table with `use`, `forbid` and `note`; write it as the glossary's example does"
        ]
    );
    assert_eq!(
        wrong("[[term]]\nsource = \"a\"\nlocale.nl = { prefer = \"b\" }"),
        [
            "3:15 unknown field `prefer`, expected one of `use`, `forbid`, `note`; write it as the glossary's example does"
        ]
    );
}

#[test]
fn a_term_that_is_kept_may_take_an_ending() {
    let text = "[[term]]\nsource = \"Reefer\"\nkeep = true\nlocale.nl = \"Rever\"\n\
                [[term]]\nsource = \"Go\"\nkeep = true\ncase = \"sensitive\"\n\
                [[term]]\nsource = \"tide\"\nlocale.fi = \"vuorovesi\"\n";
    let glossary = Glossary::read("glossary.toml", text).unwrap();
    let lacking = |source: &str, translation: &str, tag: &str| {
        glossary.lacking(source, translation, &locale(tag)).len()
    };
    for translation in ["Avaa Reeferiin", "Reeferin asetukset", "avaa reeferiin"] {
        assert_eq!(
            lacking("Open Reefer", translation, "fi"),
            0,
            "{translation}"
        );
    }
    // Not within a word, nor where it is another word.
    for translation in ["Avaa Superreefer", "Avaa Reefiin", "Avaa"] {
        assert_eq!(
            lacking("Open Reefer", translation, "fi"),
            1,
            "{translation}"
        );
    }
    // In its case.
    assert_eq!(lacking("Go on", "Gon jatko", "fi"), 0);
    assert_eq!(lacking("Go on", "Gå gott", "fi"), 1);
    // What a language says to `use` is a whole word, and so is a term in the
    // source.
    assert_eq!(lacking("The tide", "Vuorovesien", "fi"), 1);
    assert_eq!(lacking("Open Reefer", "Open Reverse", "nl"), 1);
    assert_eq!(lacking("Open Reefers", "Avaa", "fi"), 0);
}
