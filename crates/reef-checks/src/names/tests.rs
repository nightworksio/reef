use reef_model::FormatId;

use super::*;
use crate::project::tests::{catalog, plain};
use crate::project::{Source, Target};

/// A project of `messages`, each in English, and in Dutch and German.
pub(crate) fn project(messages: &[(&str, [&str; 2])]) -> Project {
    let texts = |tag: &str, texts: Vec<&str>| {
        let entries = texts.iter().enumerate();
        let entries = entries.map(|(at, text)| plain(&format!("a.{at}"), text));
        catalog(&format!("lang/{tag}.json"), tag, entries.collect())
    };
    let target = |at: usize, tag: &str| Target {
        source: 0,
        path: format!("lang/{tag}.json"),
        catalog: texts(tag, messages.iter().map(|(_, into)| into[at]).collect()),
        outdated: BTreeSet::new(),
        limits: BTreeMap::new(),
    };
    Project {
        sources: vec![Source {
            path: "lang/en.json".to_owned(),
            format: FormatId::LaravelJson,
            catalog: texts("en", messages.iter().map(|(text, _)| *text).collect()),
            kept: Vec::new(),
            faults: Vec::new(),
            libraries: BTreeMap::new(),
        }],
        targets: vec![target(0, "nl"), target(1, "de")],
        ..Project::default()
    }
}

/// Those of `names` that `project` keeps.
fn kept_of<'t>(project: &Project, names: &[&'t str]) -> Vec<&'t str> {
    let kept = kept(project, &names.iter().copied().collect());
    kept.into_iter().collect()
}

#[test]
fn a_name_is_what_translations_keep() {
    let project = project(&[
        (
            "Pay by Acme Bank 24, now",
            ["Betaal met Acme Bank 24", "Mit Acme Bank 24 zahlen"],
        ),
        (
            "Acme Bank 24 settings",
            [
                "Acme Bank 24-instellingen",
                "Einstellungen von Acme Bank 24",
            ],
        ),
        (
            "Settings of the Acmes",
            ["Instellingen van Acme", "Die Acme"],
        ),
    ]);
    let names = [
        "Acme Bank 24",
        "Acme",
        "Settings",
        "Bank 24 settings",
        "Nowhere",
        "Acm",
    ];
    // `Acme` is a word of two messages, and in the four translations of them.
    assert_eq!(kept_of(&project, &names), ["Acme", "Acme Bank 24"]);
    // A name of more words than a name has is not looked for.
    assert_eq!(kept_of(&project, &["by Acme Bank 24"]), [""; 0]);
}

#[test]
fn a_name_is_kept_by_enough_translations_and_lost_by_few() {
    let once = [("Acme one", ["Acme een", "Acme eins"])];
    assert_eq!(kept_of(&project(&once), &["Acme"]), [""; 0]);
    // Three of three, as an empty translation says nothing.
    let mut more = once.to_vec();
    more.push(("Acme two", ["Acme twee", ""]));
    assert_eq!(kept_of(&project(&more), &["Acme"]), ["Acme"]);
    // Eight for the one that has it another way, and nine.
    let mut many = vec![("Acme", ["De app", "Acme"])];
    many.extend([("Acme", ["Acme", "Acme"]); 3]);
    many.push(("Acme", ["Acme", ""]));
    assert_eq!(kept_of(&project(&many), &["Acme"]), [""; 0]);
    many.push(("Acme", ["Acme", ""]));
    assert_eq!(kept_of(&project(&many), &["Acme"]), ["Acme"]);
}

#[test]
fn a_catalog_without_its_source_teaches_no_name() {
    let mut project = project(&[
        ("Acme one", ["Acme een", "Acme eins"]),
        ("Acme two", ["Acme twee", "Acme zwei"]),
    ]);
    assert_eq!(kept_of(&project, &["Acme"]), ["Acme"]);
    project.sources.clear();
    assert_eq!(kept_of(&project, &["Acme"]), [""; 0]);
}
