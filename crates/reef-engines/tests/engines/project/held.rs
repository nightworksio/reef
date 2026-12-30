//! What is proposed is held to the glossary and the style guide, as
//! `reef check` holds what is written, and is written where the source has it.

use super::*;

const TERMS: &str = "[[term]]\nsource = \"invoice\"\nlocale.de = \"Rechnung\"\n";

/// What `engines` make of `New invoice` in German, by a `reef.toml` with
/// `more` in it and the route `route`, beside the files `of`.
fn asked(
    (route, more): (&str, &str),
    of: &[(&str, &str)],
    engines: &BTreeMap<String, Scripted>,
) -> (Vec<String>, Translated) {
    let routed = SCRIPTED.replace("default = \"scripted\"", &format!("default = {route}"));
    let config = read(&format!(
        "{routed}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n{more}"
    ));
    let english = ("lang/en.json", "{\"New invoice\": \"New invoice\"}\n");
    let project = files(&[&[english], of].concat());
    let only_de = Asked {
        locales: vec![locale("de")],
        ..Asked::default()
    };
    let (_, translated) = translate(&config, &project, engines, &only_de);
    (came(&translated), translated)
}

const ALONE: &str = "\"scripted\"";

#[test]
fn a_proposal_without_the_glossary_s_term_is_asked_for_again_and_never_written() {
    let terms = (".reef/glossary.toml", TERMS);
    let engines = scripted(&["Neue Faktura", "Neue Faktura"]);
    let (said, translated) = asked((ALONE, ""), &[terms], &engines);
    assert_eq!(
        said,
        [
            "lang/de.json de New invoice: failed: `invoice` is translated as `Rechnung`, which is \
          not here (glossary)"
        ]
    );
    assert_eq!(translated.files, []);

    let engines = scripted(&["Neue Faktura", "Neue Rechnung"]);
    let (said, translated) = asked((ALONE, ""), &[terms], &engines);
    let written = "lang/de.json de New invoice: machine by scripted";
    assert_eq!(said, [format!("{written}, 0 warned")]);
    assert_eq!(
        after(&translated, "lang/de.json"),
        "{\n  \"New invoice\": \"Neue Rechnung\"\n}\n"
    );

    // As serious as the project makes it.
    for (severity, warned) in [("warn", 1), ("off", 0)] {
        let more = format!("[checks]\nglossary = \"{severity}\"\n");
        let (said, _) = asked((ALONE, &more), &[terms], &scripted(&["Neue Faktura"]));
        assert_eq!(said, [format!("{written}, {warned} warned")], "{severity}");
    }
}

#[test]
fn a_remembered_translation_is_held_to_the_glossary_too() {
    let remembered = r#"{"source":"New invoice","target":"Neue Faktura","key":"New invoice","origin":"human","at":"2026-12-01T00:00:00Z"}
"#;
    let of = [
        (".reef/glossary.toml", TERMS),
        (".reef/memory/en-de.jsonl", remembered),
    ];
    let route = ("[\"tm-exact\", \"scripted\"]", "");
    assert_eq!(
        asked(route, &of, &scripted(&["Neue Rechnung"])).0,
        ["lang/de.json de New invoice: machine by scripted, 0 warned"]
    );
    assert_eq!(
        asked(route, &of[1..], &scripted(&[])).0,
        ["lang/de.json de New invoice: machine by tm-exact, 0 warned"]
    );
}

#[test]
fn a_proposal_is_held_to_the_style_guide_of_its_language() {
    let formal = (".reef/style/de.md", "+++\nformality = \"formal\"\n+++\n");
    let of = |more: &str| {
        asked(
            (ALONE, more),
            &[formal],
            &scripted(&["Deine Rechnung", "Dein Beleg"]),
        )
        .0
    };
    let said = of("[checks]\nformality = \"error\"\n");
    assert!(
        said[0].contains("failed: `Dein` addresses the reader informally"),
        "{said:?}"
    );
    assert_eq!(
        of(""),
        ["lang/de.json de New invoice: machine by scripted, 1 warned"]
    );
}

#[test]
fn a_new_translation_goes_beside_the_one_it_is_beside_in_the_source() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-php\"\npath = \"lang/{{locale}}/*.php\"\n"
    ));
    let english = "<?php\n\nreturn [\n    'title' => 'Title',\n    'paid' => 'Paid',\n    'due' => 'Due',\n];\n";
    let german = "<?php\n\nreturn [\n    'title' => 'Überschrift',\n\n    // Later.\n    'due' => 'Fällig',\n];\n";
    let project = files(&[("lang/en/app.php", english), ("lang/de/app.php", german)]);
    let answers = ["Bezahlt", "Überschrift", "Betaald", "Vervalt"];
    let (_, translated) = translate(&config, &project, &scripted(&answers), &Asked::default());
    assert_eq!(
        after(&translated, "lang/de/app.php"),
        german.replace(
            "'Überschrift',\n",
            "'Überschrift',\n    'paid' => 'Bezahlt',\n"
        )
    );
    // A new file has them all in the order of its source.
    assert_eq!(
        after(&translated, "lang/nl/app.php"),
        "<?php\n\nreturn [\n    'title' => 'Überschrift',\n    'paid' => 'Betaald',\n    'due' => 'Vervalt',\n];\n"
    );
}
