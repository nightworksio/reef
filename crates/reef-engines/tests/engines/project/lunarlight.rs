//! A Lunarlight crate's messages, whose file is read with others beside it.

use reef_checks::Usages;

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

const LOCK: &str = "[lock]\nnote = \"What the lock says.\"\nmessage = \"refused: {$why}\"\n\
    arguments.why = { kind = \"text\", shown = \"public\", holds = \"words\" }\n\n\
    [tried]\nnote = \"How often.\"\nmessage = \"{$n} times\"\n\
    arguments.n = { kind = \"whole\", shown = \"public\" }\n";
const BARE: &str = "$why is somebody else's words, and no colon or quote introduces them";

fn lock(locales: &str) -> Config {
    read(&format!(
        "{SCRIPTED}[[catalog]]\nformat = \"lunarlight\"\npath = \"messages/{{locale}}.toml\"\n{locales}"
    ))
}

#[test]
fn an_engine_is_held_to_what_the_crate_would_refuse() {
    let project = files(&[
        ("messages/catalog.toml", "prefix = \"door\"\n"),
        ("messages/en.toml", LOCK),
    ]);
    // Each is asked for once, and what failed once more: German is then right,
    // and Dutch is not. A number may be written less plainly than the English
    // writes it.
    let answers = [
        "abgelehnt, weil {$why}",
        "{$n :integer} Mal",
        "geweigerd om {$why}",
        "{$n :integer} keer",
        "abgelehnt: {$why}",
        "geweigerd want {$why}",
    ];
    let engines = scripted(&answers);
    let (notes, translated) = translate(&lock(""), &project, &engines, &Asked::default());
    assert_eq!(notes, []);
    assert_eq!(
        came(&translated),
        [
            "messages/de.toml de door.lock: machine by scripted, 0 warned",
            "messages/de.toml de door.tried: machine by scripted, 0 warned",
            &format!("messages/nl.toml nl door.lock: failed: {BARE} (placeholders)"),
            "messages/nl.toml nl door.tried: machine by scripted, 0 warned",
        ]
    );
    let german = after(&translated, "messages/de.toml");
    assert!(german.contains("abgelehnt: {$why}"), "{german}");
    let dutch = after(&translated, "messages/nl.toml");
    assert!(!dutch.contains("geweigerd"), "{dutch}");
}

/// What the gate says of the placeholders and the syntax of a crate, by
/// `config`.
fn gate(config: &Config) -> Vec<String> {
    let dutch = "[lock]\nmessage = \"geweigerd om {$why}\"\nstate = \"reviewed\"\nsource = \"0\"\n";
    let settings = "prefix = \"door\"\nsentences = [\"gone\"]\n";
    let english = LOCK.replace("refused: {$why}", "refused as {$why}");
    let project = files(&[
        ("messages/catalog.toml", settings),
        ("messages/en.toml", &english),
        ("messages/nl.toml", dutch),
    ]);
    let paths = project.paths();
    let whole = project::Project {
        config,
        files: &project,
        paths: &paths,
        code: None,
    };
    let gathered = now(project::gather(&whole, &Asked::default(), &clock())).unwrap();
    let usages = Usages::Unscanned("no code".to_owned());
    let report = reef_checks::check(&gathered, config, &usages);
    let checks = report.checks().iter();
    checks
        .filter(|one| ["placeholders", "syntax"].contains(&one.id()))
        .map(|one| {
            let found = one.finding();
            let at = found.location().map_or("", |at| at.file());
            format!("{} {at}: {}", found.status().as_str(), found.what())
        })
        .collect()
}

#[test]
fn the_gate_says_what_the_crate_would_refuse() {
    let (english, dutch) = (
        format!("messages/en.toml: `door.lock` in en: {BARE}"),
        format!("messages/nl.toml: `door.lock` in nl: {BARE}"),
    );
    let gone = "messages/catalog.toml: `door.gone` in en: `sentences` names the group, and no message is in it";
    assert_eq!(
        gate(&lock("")),
        [
            format!("fail {english}"),
            format!("fail {dutch}"),
            format!("fail {gone}"),
        ]
    );
    let lenient = lock("[checks]\nplaceholders = \"warn\"\nsyntax = \"off\"\n");
    assert_eq!(
        gate(&lenient),
        [format!("warn {english}"), format!("warn {dutch}")]
    );
}
