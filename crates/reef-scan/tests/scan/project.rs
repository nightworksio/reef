//! A whole project, scanned where it is and never copied: `just scan <dir>`.

use std::collections::BTreeMap;
use std::path::Path;
use std::{env, fs};

use reef_config::Config;
use reef_formats::{File, format, places};
use reef_scan::{Confidence, Index, Keys, Settings, Usage, Written};

use crate::{short, walk};

/// Directories that are not the project's, which `reef init` passes over.
const OTHERS: &[&str] = &[
    "build",
    "dist",
    "node_modules",
    "target",
    "vendor",
    "storage",
];

/// Adds every file under `before` in `root` to `files`.
fn list(root: &Path, before: &str, files: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(before))
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{before}{name}");
        if entry.file_type().is_ok_and(|kind| !kind.is_dir()) {
            files.push(path);
        } else if !name.starts_with('.') && !OTHERS.contains(&name.as_str()) {
            list(root, &format!("{path}/"), files);
        }
    }
}

/// The keys of the project's catalogs in its source language.
fn keys(root: &Path, config: &Config, files: &[String]) -> Keys {
    let project = &config.project;
    let mut keys = Vec::new();
    for catalog in &project.catalogs {
        let Some(reader) = format(catalog.format) else {
            continue;
        };
        let places = places(project, catalog, files);
        for place in places.iter().filter(|place| place.locale == project.source) {
            let Ok(text) = fs::read_to_string(root.join(&place.path)) else {
                continue;
            };
            let file = File {
                files: catalog,
                place,
                source: &project.source,
                text: &text,
            };
            for read in reader.read(&file).into_iter().flatten() {
                keys.extend(read.entries.into_iter().map(|entry| entry.key));
            }
        }
    }
    keys.into_iter().collect()
}

/// How many of each.
fn tally<'a>(items: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, usize> {
    let mut counts = BTreeMap::new();
    for item in items {
        *counts.entry(item).or_default() += 1;
    }
    counts
}

/// The namespace of the key a usage asks for: `tax` of `tax::page.title`.
fn namespace(usage: &Usage) -> &str {
    let key = usage.targets.first().and_then(|target| target.as_literal());
    let key = key.unwrap_or_default();
    key.split_once("::").map_or("", |(namespace, _)| namespace)
}

/// What the usages are.
fn usages(index: &Index) {
    let usages = index.usages();
    let count = |kind: fn(&Written) -> bool| usages.iter().filter(|usage| kind(&usage.key)).count();
    println!("files scanned: {}", index.files());
    println!("usages: {}", usages.len());
    println!(
        "  literal: {}",
        count(|key| matches!(key, Written::Literal(_)))
    );
    println!(
        "  patterns: {}",
        count(|key| matches!(key, Written::Pattern(_)))
    );
    println!("  unknown: {}", count(|key| *key == Written::Unknown));
    for confidence in [Confidence::High, Confidence::Medium, Confidence::Low] {
        let many = usages.iter().filter(|usage| usage.confidence == confidence);
        println!("  {confidence:?}: {}", many.count());
    }
    println!(
        "by call: {:#?}",
        tally(usages.iter().map(|usage| usage.call.as_str()))
    );
    let dynamic = usages.iter().filter(|usage| usage.is_dynamic());
    let patterns: Vec<String> = dynamic
        .map(|usage| usage.key.pattern().to_string())
        .collect();
    let patterns = tally(patterns.iter().map(String::as_str));
    println!(
        "dynamic patterns ({} distinct): {patterns:#?}",
        patterns.len()
    );
    println!("mentions: {}", index.mentions().len());
    println!(
        "problems: {:?}",
        tally(index.problems().iter().map(|problem| problem.code))
    );
    for problem in index.problems().iter().take(40) {
        let at = problem.at.position.line;
        println!(
            "  {}:{at} {} {}",
            problem.file, problem.code, problem.message
        );
    }
}

/// What the usages are of the catalogs' keys.
fn matched(index: &Index, keys: &Keys) {
    let unused = index.unused(keys);
    let missing = index.missing(keys);
    println!("catalog keys (source): {}", keys.iter().count());
    let names = unused
        .iter()
        .map(|key| key.as_str().split_once("::").map_or("", |(name, _)| name));
    println!("unused: {}, by namespace: {:?}", unused.len(), tally(names));
    for key in &unused {
        println!("  unused: {key}");
    }
    let text = missing.iter().filter(|usage| usage.is_text()).count();
    let names = tally(missing.iter().map(|usage| namespace(usage)));
    println!(
        "missing: {} ({text} look like text), by namespace: {names:?}",
        missing.len()
    );
    for usage in &missing {
        println!("  missing: {}", short(usage));
    }
}

/// The texts the code shows that no call translates.
fn phrases(index: &Index) {
    let phrases = index.phrases();
    let files = tally(phrases.iter().map(|phrase| phrase.file.as_str()));
    println!("hard-coded: {} in {} files", phrases.len(), files.len());
    for phrase in phrases {
        println!("  text: {}:{} {}", phrase.file, phrase.line, phrase.text);
    }
}

/// The `reef.toml` of the project in `root`: the one in `REEF_SCAN_CONFIG`,
/// kept outside the project, or else the one `reef init` would write.
fn setup(root: &Path, files: &[String]) -> String {
    if let Ok(path) = env::var("REEF_SCAN_CONFIG") {
        let text = fs::read_to_string(&path).expect("the reef.toml in REEF_SCAN_CONFIG");
        println!("reef.toml from {path}:\n{text}");
        return text;
    }
    let read = |file: &str| fs::read_to_string(root.join(file)).ok();
    let init = reef_config::init(files, &read).expect("a reef.toml");
    println!("reef init:\n{}", init.toml);
    for (path, namespace) in &init.guessed {
        println!("guessed: {path} as {namespace}");
    }
    init.toml
}

/// Counts what a scan of the project in `REEF_SCAN` finds, set up as
/// [`setup`] says.
#[test]
#[ignore = "reads the project in REEF_SCAN"]
fn a_whole_project() {
    let Ok(root) = env::var("REEF_SCAN") else {
        return;
    };
    let root = Path::new(&root);
    let mut files = Vec::new();
    list(root, "", &mut files);
    let text = setup(root, &files);
    let config = reef_config::read("reef.toml", &text).expect("a config");
    let index = walk(root, &Settings::new(&config));
    usages(&index);
    phrases(&index);
    matched(&index, &keys(root, &config, &files));
}
