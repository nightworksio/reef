//! What the library that shows the messages asks, beside their syntax.

use reef_formats::{Fault, FaultKind, File, places};
use reef_model::CatalogFiles;

use super::*;

const BARE: &str = "$why is somebody else's words, and no colon or quote introduces them";

/// A Lunarlight crate whose English is translated into Dutch as `lock` and
/// `tried`, and whose library finds `faults` with the English.
fn crate_of(lock: &str, tried: &str, faults: Vec<Faulty>) -> Project {
    let english = "[lock]\nnote = \"n\"\nmessage = \"refused: {$why}\"\n\
                   arguments.why = { kind = \"text\", shown = \"public\", holds = \"words\" }\n\
                   [tried]\nnote = \"n\"\nmessage = \"{$n} times\"\n\
                   arguments.n = { kind = \"whole\", shown = \"public\" }\n";
    let files = CatalogFiles {
        format: FormatId::Lunarlight,
        path: "messages/{locale}.toml".to_owned(),
        source: None,
        syntax: Syntax::Mf2,
        states: None,
        front_matter: Vec::new(),
        namespace: None,
    };
    let path = "messages/en.toml".to_owned();
    let whole = reef_model::Project {
        source: locale("en"),
        locales: vec![locale("nl")],
        catalogs: Vec::new(),
        roots: Vec::new(),
    };
    let mut place = places(&whole, &files, std::slice::from_ref(&path)).remove(0);
    place.hold("messages/catalog.toml".to_owned(), "prefix = \"door\"");
    let file = File {
        files: &files,
        place: &place,
        source: &whole.source,
        text: english,
    };
    let format = reef_formats::format(FormatId::Lunarlight).unwrap();
    let written = |key, text| entry(key, Message::new(Syntax::Mf2, text));
    let dutch = vec![written("door.lock", lock), written("door.tried", tried)];
    Project {
        sources: vec![Source {
            catalog: format.read(&file).unwrap().remove(0),
            libraries: format.libraries(&file).unwrap(),
            path,
            format: FormatId::Lunarlight,
            kept: Vec::new(),
            faults,
        }],
        targets: vec![Target {
            source: 0,
            path: "messages/nl.toml".to_owned(),
            catalog: catalog("messages/nl.toml", "nl", dutch),
            outdated: BTreeSet::new(),
            limits: BTreeMap::new(),
        }],
        ..Project::default()
    }
}

/// What the gate says of the placeholders and the syntax of `project`.
fn found(project: &Project, more: &str) -> Vec<String> {
    let usages = Usages::Unscanned("no code".to_owned());
    let mut found = said(&check(project, &config(more), &usages));
    found.retain(|one| one.contains("placeholders: ") || one.contains("syntax: "));
    found
}

#[test]
fn a_translation_is_held_to_what_the_message_declares() {
    // An argument may be written less plainly than the English writes it.
    let whole = crate_of("geweigerd: {$why}", "{$n :integer} keer", Vec::new());
    assert_eq!(found(&whole, ""), [""; 0]);
    let wrong = crate_of("geweigerd om {$why}", "{$n :date} {$m}", Vec::new());
    let at = "at messages/nl.toml";
    assert_eq!(
        found(&wrong, ""),
        [
            format!("fail placeholders: `door.lock` in nl: {BARE} {at}"),
            format!(
                "fail placeholders: `door.tried` in nl: the source has no such argument: `m` {at}"
            ),
            format!(
                "fail placeholders: `door.tried` in nl: $n is a whole, which :date does not write {at}"
            ),
        ]
    );
}

#[test]
fn a_fault_of_the_english_is_as_serious_as_its_check() {
    let fault = |kind, what: &str| Faulty {
        path: "messages/catalog.toml".to_owned(),
        key: Key::new("door.gone"),
        fault: Fault {
            kind,
            what: what.to_owned(),
        },
    };
    let faults = vec![
        fault(FaultKind::Argument, "one"),
        fault(FaultKind::Message, "other"),
    ];
    let project = crate_of("geweigerd: {$why}", "{$n} keer", faults);
    let argument = "placeholders: `door.gone` in en: one at messages/catalog.toml";
    let message = "syntax: `door.gone` in en: other at messages/catalog.toml";
    assert_eq!(
        found(&project, ""),
        [format!("fail {argument}"), format!("fail {message}")]
    );
    let lenient = "[checks]\nplaceholders = \"off\"\nsyntax = \"warn\"\n";
    assert_eq!(found(&project, lenient), [format!("warn {message}")]);
}
