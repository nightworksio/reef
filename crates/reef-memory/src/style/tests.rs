use super::*;
use crate::testing::locale;

const DUTCH: &str = "+++
formality = \"informal\"
tone = \"friendly and short\"
max_ratio = 1.3

[markers]
informal = [\"je\", \"jij\", \"jouw\"]

[[rule]]
avoid = \"Klik hier\"
prefer = \"a link that says where it leads\"
note = \"Screen readers list links by their text.\"
+++

We write the way we speak to a friend.
";

fn dutch() -> StyleGuide {
    StyleGuide::read(&locale("nl"), "nl.md", DUTCH).unwrap()
}

#[test]
fn a_locale_without_a_guide_has_the_preset() {
    let guide = StyleGuide::preset(&locale("de-AT"));
    assert_eq!(guide.formality, Formality::Any);
    assert!(guide.markers.formal.contains(&"Sie".to_owned()));
    assert_eq!(
        (guide.tone, guide.max_ratio, guide.rules.len()),
        (None, None, 0)
    );
    assert_eq!(
        StyleGuide::preset(&locale("ja")).markers,
        Markers::default()
    );
}

#[test]
fn a_guide_is_its_settings_and_its_free_text() {
    let guide = dutch();
    assert_eq!(guide.formality, Formality::Informal);
    assert_eq!(guide.tone.as_deref(), Some("friendly and short"));
    assert_eq!(guide.max_ratio, Some(1.3));
    assert_eq!(
        guide.markers.formal,
        ["u", "uw"],
        "the preset stays where the guide names none"
    );
    assert_eq!(guide.markers.informal, ["je", "jij", "jouw"]);
    assert_eq!(
        guide.rules[0].prefer.as_deref(),
        Some("a link that says where it leads")
    );
    assert_eq!(guide.guidance, "\nWe write the way we speak to a friend.\n");
    let windows = DUTCH.replace('\n', "\r\n");
    let guide = StyleGuide::read(&locale("nl"), "nl.md", &windows).unwrap();
    assert_eq!(guide.formality, Formality::Informal);
    assert_eq!(
        guide.guidance,
        "\r\nWe write the way we speak to a friend.\r\n"
    );
}

#[test]
fn a_guide_without_settings_is_free_text_alone() {
    let guide = StyleGuide::read(&locale("nl"), "nl.md", "Just text.\n+++\n").unwrap();
    assert_eq!(guide.guidance, "Just text.\n+++\n");
    assert_eq!(guide.formality, Formality::Any);
    let empty = StyleGuide::read(&locale("nl"), "nl.md", "+++\n+++").unwrap();
    assert_eq!(empty.guidance, "");
}

#[test]
fn the_words_that_address_the_reader_are_found_each_way() {
    let guide = dutch();
    let text = "Wil je uw gegevens opslaan? U kunt jouw account wijzigen.";
    let found: Vec<(Formality, &str)> = guide
        .address(text)
        .iter()
        .map(|address| (address.formality, &text[address.range.clone()]))
        .collect();
    assert_eq!(
        found,
        [
            (Formality::Informal, "je"),
            (Formality::Formal, "uw"),
            (Formality::Formal, "U"),
            (Formality::Informal, "jouw"),
        ]
    );
    let off: Vec<&str> = guide
        .mismatches(text)
        .iter()
        .map(|address| address.word)
        .collect();
    assert_eq!(off, ["uw", "u"]);
    assert_eq!(StyleGuide::preset(&locale("nl")).mismatches(text), []);
    let german = StyleGuide::preset(&locale("de"));
    let words: Vec<&str> = german
        .address("Sie sagt, sie kommt")
        .iter()
        .map(|address| address.word)
        .collect();
    assert_eq!(words, ["Sie"]);
}

#[test]
fn what_a_rule_avoids_is_found() {
    let guide = dutch();
    let found = guide.avoided("Klik hier of KLIK HIER");
    let ranges: Vec<Range<usize>> = found.iter().map(|(_, range)| range.clone()).collect();
    assert_eq!(ranges, [0..9, 13..22]);
    assert_eq!(found[0].0.avoid, "Klik hier");
}

#[test]
fn a_mistake_in_the_settings_names_its_line() {
    let wrong = |text: &str| {
        let errors = StyleGuide::read(&locale("nl"), "nl.md", text).unwrap_err();
        let mistake = &errors.mistakes[0];
        format!(
            "{}:{} {}; {}",
            mistake.line, mistake.column, mistake.what, mistake.fix
        )
    };
    assert_eq!(
        wrong("+++\nformality = \"formal\"\n"),
        "1:1 the settings are not closed; end them with a line of `+++`"
    );
    assert_eq!(
        wrong("+++\nformality = \"polite\"\n+++\n"),
        "2:13 unknown variant `polite`, expected one of `any`, `formal`, `informal`; write it as the style guide's example does"
    );
    assert_eq!(
        wrong("+++\nmax_ratio = 0.0\n+++\n"),
        "2:13 `max_ratio` is 0; write a number above 0, such as 1.4"
    );
    assert_eq!(
        wrong("+++\n[[rule]]\navoid = \"  \"\n+++\n"),
        "3:9 a rule avoids nothing; write what to avoid in `avoid`"
    );
}
