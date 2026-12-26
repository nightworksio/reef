//! What bounds a run: a listing's length, the workflow, the budget and the
//! messages asked for.

use super::*;

/// A project of the App Store's listing in `en-US`, translated into
/// `de-DE`, with `more` in its `reef.toml`.
fn listing(more: &str) -> Config {
    let text = format!(
        "[project]\nsource = \"en-US\"\nlocales = [\"de-DE\"]\n{SCRIPTED}\
         [[catalog]]\nformat = \"fastlane\"\npath = \"fastlane/metadata/{{locale}}/*.txt\"\n{more}"
    );
    reef_config::read("reef.toml", &text).unwrap_or_else(|errors| panic!("{errors}"))
}

#[test]
fn a_store_listing_is_held_to_the_bytes_its_store_counts() {
    let of = [
        ("fastlane/metadata/en-US/keywords.txt", "cheap,fast\n"),
        ("fastlane/metadata/en-US/name.txt", "App\n"),
    ];
    // Sixty characters, and a hundred and twenty bytes: more than the
    // hundred the App Store takes for its keywords.
    let keywords = "ä".repeat(60);
    let answers = [keywords.as_str(), "Name\n"];
    let translated = scripted_run(&listing("[checks]\nlength = \"error\"\n"), &of, &answers);
    let said = came(&translated);
    assert!(
        said[0].starts_with("fastlane/metadata/de-DE/keywords.txt de-DE keywords: failed: "),
        "{said:?}"
    );
    assert!(said[0].contains("120 bytes"), "{said:?}");
    // A field ends at its last word, which a file of one cannot take.
    assert!(
        said[1].starts_with(
            "fastlane/metadata/de-DE/name.txt de-DE name: refused: its file cannot take it"
        ),
        "{said:?}"
    );
    assert_eq!(translated.files, []);

    let translated = scripted_run(&listing(""), &of, &[&keywords, "Name"]);
    assert_eq!(
        came(&translated),
        [
            "fastlane/metadata/de-DE/keywords.txt de-DE keywords: machine by scripted, 1 warned",
            "fastlane/metadata/de-DE/name.txt de-DE name: machine by scripted, 0 warned",
        ]
    );
}

#[test]
fn what_the_workflow_does_not_take_is_refused() {
    let mut config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n"
    ));
    config.workflow.default.machine = None;
    let of = [("lang/en.json", "{\"Open\": \"Open\"}\n")];
    let only_de = Asked {
        locales: vec![locale("de")],
        ..Asked::default()
    };
    let project = files(&of);
    let (_, translated) = translate(&config, &project, &scripted(&["Öffnen"]), &only_de);
    let said = came(&translated);
    assert!(
        said[0].starts_with("lang/de.json de Open: refused: "),
        "{said:?}"
    );
    assert_eq!(translated.files, []);
}

#[test]
fn a_run_stops_asking_where_its_budget_is_spent() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n\
         [context]\nbudget = {{ tokens = 1 }}\n"
    ));
    let of = [
        ("lang/en.json", "{\"Open\": \"Open\"}\n"),
        (".reef/style/de.md", "Use the formal Sie.\n"),
    ];
    let translated = scripted_run(&config, &of, &[]);
    assert_eq!(
        came(&translated),
        [
            "lang/de.json de Open: stopped",
            "lang/nl.json nl Open: stopped"
        ]
    );
}

#[test]
fn a_run_asked_for_messages_translates_those_alone_again() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{{locale}}.json\"\n"
    ));
    // Neither has a record: each waits as an engine's would.
    let project = files(&[
        (
            "lang/en.json",
            "{\"Invoices\": \"Invoices\", \"Paid\": \"Paid\"}\n",
        ),
        ("lang/de.json", "{\"Invoices\": \"Rechnungen\"}\n"),
    ]);
    let asked = Asked {
        locales: vec![locale("de")],
        messages: BTreeSet::from([("lang/de.json".to_owned(), Key::new("Invoices"))]),
        ..Asked::default()
    };
    let (_, translated) = translate(&config, &project, &scripted(&["Belege"]), &asked);
    assert_eq!(
        came(&translated),
        ["lang/de.json de Invoices: machine by scripted, 0 warned"]
    );
    assert_eq!(
        after(&translated, "lang/de.json"),
        "{\"Invoices\": \"Belege\"}\n"
    );
}
