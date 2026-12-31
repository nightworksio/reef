//! A Lunarlight crate's messages, whose file is read with others beside it.

use super::*;

#[test]
fn a_crates_messages_are_translated_beside_their_english() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"lunarlight\"\npath = \"crates/*/messages/{{locale}}.toml\"\n"
    ));
    let settings = "prefix = \"door\"\n";
    let english = "[shut]\nnote = \"On the door.\"\nmessage = \"shut\"\n\n\
        [moved]\nnote = \"On the door.\"\nmessage = \"moved\"\n\n\
        [open]\nnote = \"On the door.\"\nmessage = \"open\"\n";
    // One is reviewed, one is of older words, and one is not there.
    let shut = "[shut]\nmessage = \"zu\"\nstate = \"reviewed\"\nsource = \"2a1db49adbe0e828\"\n";
    let german =
        format!("{shut}\n[moved]\nmessage = \"weg\"\nstate = \"reviewed\"\nsource = \"0\"\n");
    let at = |name: &str| format!("crates/door/messages/{name}");
    let project = files(&[
        (&at("catalog.toml"), settings),
        (&at("en.toml"), english),
        (&at("de.toml"), &german),
        (&at("nl.toml"), ""),
    ]);
    let asked = Asked {
        outdated: true,
        ..Asked::default()
    };
    let engines = scripted(&["umgezogen", "auf", "dicht", "verhuisd", "open"]);
    let (notes, translated) = translate(&config, &project, &engines, &asked);
    assert_eq!(notes, []);
    let new = |key: &str, text: &str, source: &str| {
        format!("[{key}]\nmessage = \"{text}\"\nstate = \"draft\"\nsource = \"{source}\"\n")
    };
    assert_eq!(
        after(&translated, &at("de.toml")),
        format!(
            "{shut}\n{}\n{}",
            new("moved", "umgezogen", "5edd1832df25e2f1"),
            new("open", "auf", "2348f99874421257")
        )
    );
    assert_eq!(
        after(&translated, &at("nl.toml")),
        format!(
            "{}\n{}\n{}",
            new("shut", "dicht", "2a1db49adbe0e828"),
            new("moved", "verhuisd", "5edd1832df25e2f1"),
            new("open", "open", "2348f99874421257")
        )
    );

    // Without the English beside it, it is said and nothing is written.
    let alone = files(&[(&at("en.toml"), english), (&at("de.toml"), &german)]);
    let (notes, translated) = translate(&config, &alone, &scripted(&[]), &asked);
    assert_eq!(translated.files, []);
    let what = "it cannot be read: it is read with `crates/door/messages/catalog.toml`, and that is not there";
    assert_eq!(
        notes
            .iter()
            .map(|note| note.what.as_str())
            .collect::<Vec<_>>(),
        [what]
    );
}

#[test]
fn a_file_beside_a_catalog_that_does_not_read_is_named() {
    let config = read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"lunarlight\"\npath = \"messages/{{locale}}.toml\"\n"
    ));
    let project = files(&[("messages/en.toml", "")]);
    put(&project, "messages/catalog.toml", b"\xff");
    let (notes, translated) = translate(&config, &project, &scripted(&[]), &Asked::default());
    assert_eq!(translated.files, []);
    let what =
        "it is read with `messages/catalog.toml`: it is not UTF-8 text, which is all Reef writes";
    let said: Vec<(&str, &str)> = notes
        .iter()
        .map(|note| (note.path.as_str(), note.what.as_str()))
        .collect();
    assert_eq!(said, [("messages/en.toml", what)]);
}
