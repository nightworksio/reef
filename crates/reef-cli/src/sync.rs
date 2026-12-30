//! `reef sync`: the project's files and its store brought together, in
//! `hybrid` truth.

use std::fmt::Write as _;
use std::path::Path;

use lunarlight_clock::SystemClock;
use lunarlight_files_std::Directory;
use lunarlight_shown::Shown;
use reef_model::Key;
use reef_store::{Hybrid, Mode, Synced, SyncedSheet};

use crate::pseudo::counted;
use crate::server::{self, Stopped, refused};
use crate::translate::Environment;
use crate::{database, walk};

/// How it is used.
pub(crate) const USAGE: &str = "reef sync [--config <file>] [--dry-run]";

/// The most keys of a kind that are named for one catalog.
const NAMED: usize = 10;

/// Syncs the project at `root` with the store `environment` names, and
/// answers its exit code, 1 where something is not settled, and its report.
pub(crate) fn sync(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> Result<(u8, String), Stopped> {
    let given = server::options(arguments, &["--config"], &["--dry-run"]);
    let given = given.map_err(|why| Stopped::Usage(why, USAGE))?;
    let dry = given.iter().any(|(name, _)| *name == "--dry-run");
    let file = given.iter().rfind(|(name, _)| *name == "--config");
    let config = server::read(root, file.map(|(_, file)| *file))?;
    if Mode::of(config.truth) != Mode::Hybrid {
        return Err(refused(
            "a sync keeps the files and the store in step, which is `hybrid` truth; set `truth = \
             \"hybrid\"` in `[project]`",
        ));
    }
    server::blocking(async {
        let (kv, space) = database::opened(&config, environment).await?;
        let paths = walk::files(root, &config);
        let files = Directory::new(root);
        let hybrid = Hybrid::new(&config, &files, &kv, space);
        let synced = hybrid.sync(&paths, &SystemClock, dry).await;
        Ok((u8::from(!synced.is_settled()), said(&synced, dry)))
    })
}

/// What there is to say of `synced`, which is only looked at where `dry`.
fn said(synced: &Synced, dry: bool) -> String {
    let mut said = String::new();
    let changed = synced.sheets.iter().filter(|one| !one.is_unchanged());
    for sheet in changed {
        let at = &sheet.sheet;
        let _ = writeln!(said, "{} ({})", Shown(&at.path), at.locale);
        for (to, keys) in [("file", &sheet.to_file), ("store", &sheet.to_store)] {
            if !keys.is_empty() {
                let _ = writeln!(said, "  to the {to}: {}", named(keys));
            }
        }
        for conflict in &sheet.conflicts {
            let _ = writeln!(said, "  in conflict: {conflict}");
        }
        for (key, why) in &sheet.unwritten {
            let (key, why) = (Shown(key.as_str()), Shown(why));
            let _ = writeln!(said, "  left as it is: `{key}`: {why}");
        }
    }
    for (sheet, why) in &synced.failed {
        let (path, why) = (Shown(&sheet.path), Shown(why));
        let _ = writeln!(said, "{path} ({}) is not synced: {why}", sheet.locale);
    }
    if !said.is_empty() {
        said.push('\n');
    }
    let total = |of: fn(&SyncedSheet) -> usize| synced.sheets.iter().map(of).sum::<usize>();
    let _ = write!(
        said,
        "{}{} to the files, {} to the store; {} in conflict, {} left as they are, {} not synced.",
        if dry { "Nothing is written: " } else { "" },
        counted(total(|one| one.to_file.len()), "message"),
        total(|one| one.to_store.len()),
        total(|one| one.conflicts.len()),
        total(|one| one.unwritten.len()),
        counted(synced.failed.len(), "catalog"),
    );
    if !dry && total(|one| one.conflicts.len()) > 0 {
        said.push_str(
            "\nWhat is in conflict waits in the conflict queue, as it is on both sides, until \
             somebody chooses.",
        );
    }
    said
}

/// The first of `keys`, and how many more there are.
pub(crate) fn named(keys: &[Key]) -> String {
    let first = keys.iter().take(NAMED);
    let first: Vec<String> = first
        .map(|key| format!("`{}`", Shown(key.as_str())))
        .collect();
    let more = keys.len().saturating_sub(NAMED);
    let more = (more > 0).then(|| format!(" and {more} more"));
    format!("{}{}", first.join(", "), more.unwrap_or_default())
}

#[cfg(test)]
mod tests;
