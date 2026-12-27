//! Usages, found in small projects of each framework and matched with keys.

#![cfg(test)]
// A project is walked on disk, as the binary walks it.
#![expect(
    clippy::disallowed_methods,
    clippy::print_stdout,
    reason = "a test reads its fixtures from disk, and says what a project held"
)]

mod blade;
mod fuzz;
mod index;
mod laravel;
mod phrases;
mod project;
mod rust;
mod script;
mod settings;

use std::fmt::Write;
use std::fs;
use std::path::Path;

use reef_config::{Framework, Scan};
use reef_scan::{Index, Settings, Usage, Written};

/// The files of the project at `root` that `settings` read, walked as the
/// binary would walk it: from the root, without the directories it skips.
#[must_use]
pub fn walk(root: &Path, settings: &Settings) -> Index {
    let mut index = Index::new(settings);
    let mut files = Vec::new();
    collect(root, "", settings, &mut files);
    files.sort();
    for path in files {
        let Ok(text) = fs::read_to_string(root.join(&path)) else {
            continue;
        };
        if let Some(found) = reef_scan::scan(settings, &path, &text) {
            index.add(&path, found);
        }
    }
    index
}

fn collect(root: &Path, directory: &str, settings: &Settings, files: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(root.join(directory)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if directory.is_empty() {
            name
        } else {
            format!("{directory}/{name}")
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && !settings.skips(&path) {
            collect(root, &path, settings, files);
        } else if kind.is_file() && settings.language(&path).is_some() {
            files.push(path);
        }
    }
}

/// The fixture project called `name`, scanned for `frameworks`.
#[must_use]
pub fn fixture(name: &str, frameworks: &[Framework]) -> Index {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    walk(&root, &Settings::of(frameworks, &Scan::default()))
}

/// A usage, written short: where, what is called, the key, what it may be,
/// how sure, in what and with what.
pub fn short(usage: &Usage) -> String {
    let key = match &usage.key {
        Written::Literal(key) => format!("'{key}'"),
        Written::Pattern(pattern) => format!("~{pattern}"),
        Written::Unknown => "?".to_owned(),
    };
    let targets: Vec<String> = usage.targets.iter().map(ToString::to_string).collect();
    let mut short = format!(
        "{}:{}:{} {} {key} [{}] {:?}",
        usage.file,
        usage.at.position.line,
        usage.at.position.column,
        usage.call,
        targets.join(", "),
        usage.confidence,
    );
    if let Some(component) = &usage.component {
        let _ = write!(short, " in {component}");
    }
    if !usage.variables.is_empty() {
        let _ = write!(short, " with {}", usage.variables.join(", "));
    }
    short
}

/// Every usage of `index`, written short.
pub fn usages(index: &Index) -> Vec<String> {
    index.usages().iter().map(short).collect()
}
