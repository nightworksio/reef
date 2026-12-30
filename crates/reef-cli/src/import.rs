//! `reef import`: the project's files put into the store of `store` truth.

use std::fmt::Write as _;
use std::path::Path;

use lunarlight_clock::SystemClock;
use lunarlight_files_std::Directory;
use lunarlight_shown::Shown;
use reef_store::{Imported, ImportedSheet, Mode};

use crate::pseudo::counted;
use crate::server::{self, Stopped, refused};
use crate::sync::named;
use crate::translate::Environment;
use crate::{database, walk};

/// How it is used.
pub(crate) const USAGE: &str = "reef import [--config <file>]";

/// Imports the project at `root` into the store `environment` names, and
/// answers its exit code, 1 where something was not imported, and its report.
pub(crate) fn import(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> Result<(u8, String), Stopped> {
    let given = server::options(arguments, &["--config"], &[]);
    let given = given.map_err(|why| Stopped::Usage(why, USAGE))?;
    let config = server::read(root, given.last().map(|(_, file)| *file))?;
    match Mode::of(config.truth) {
        Mode::Store => {}
        Mode::Files => {
            return Err(refused(
                "in `files` truth the catalogs are the truth, and there is no store to put them \
                 in; `reef import` fills the store of `store` truth",
            ));
        }
        Mode::Hybrid => {
            return Err(refused(
                "in `hybrid` truth `reef sync` puts the files' messages in the store, the first \
                 ones too",
            ));
        }
    }
    server::blocking(async {
        let (kv, space) = database::opened(&config, environment).await?;
        let files = Directory::new(root);
        let paths = walk::files(root, &config);
        let from = (&files, &kv, &space);
        let imported = reef_store::import(&config, from, &paths, &SystemClock).await;
        let whole = imported.failed.is_empty()
            && imported.sheets.iter().all(|one| one.undecided.is_empty());
        Ok((u8::from(!whole), said(&imported)))
    })
}

/// What there is to say of what was `imported`.
fn said(imported: &Imported) -> String {
    let mut said = String::new();
    for sheet in &imported.sheets {
        let mut lines = String::new();
        for (what, keys) in [
            ("into the store", &sheet.written),
            ("out of the store", &sheet.removed),
            ("left as the store has it", &sheet.left),
        ] {
            if !keys.is_empty() {
                let _ = writeln!(lines, "  {what}: {}", named(keys));
            }
        }
        for conflict in &sheet.undecided {
            let _ = writeln!(lines, "  not imported: {conflict}");
        }
        if !lines.is_empty() {
            let at = &sheet.sheet;
            let _ = write!(said, "{} ({})\n{lines}", Shown(&at.path), at.locale);
        }
    }
    for (sheet, why) in &imported.failed {
        let (path, why) = (Shown(&sheet.path), Shown(why));
        let _ = writeln!(said, "{path} ({}) is not imported: {why}", sheet.locale);
    }
    if !said.is_empty() {
        said.push('\n');
    }
    let total = |of: fn(&ImportedSheet) -> usize| imported.sheets.iter().map(of).sum::<usize>();
    let _ = write!(
        said,
        "{} into the store, {} out of it; {} left as the store has them, {} in conflict, {} not \
         imported.",
        counted(total(|one| one.written.len()), "message"),
        total(|one| one.removed.len()),
        total(|one| one.left.len()),
        total(|one| one.undecided.len()),
        counted(imported.failed.len(), "catalog"),
    );
    said
}

#[cfg(test)]
mod tests;
