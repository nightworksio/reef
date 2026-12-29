//! `reef pseudo`: the test language, written beside each source catalog.

use std::fmt::Write as _;
use std::path::Path;

use lunarlight_clock::SystemClock;
use lunarlight_files_std::Directory;
use lunarlight_shown::Shown;
use reef_config::Config;
use reef_engines::project::{self, Project, Pseudo};

use crate::server::{Stopped, configured, options, refused};
use crate::walk;

/// How it is used.
pub(crate) const USAGE: &str = "reef pseudo [--config <file>] [--dry-run] [--remove]";

/// Writes the test language of the project at `root`, or removes it, and
/// answers what there is to say about it.
pub(crate) fn pseudo(root: &Path, arguments: &[&str]) -> Result<String, Stopped> {
    let given = options(arguments, &["--config"], &["--dry-run", "--remove"]);
    let given = given.map_err(|why| Stopped::Usage(why, USAGE))?;
    let has = |switch| given.iter().any(|(name, _)| *name == switch);
    let file = given.iter().rfind(|(name, _)| *name == "--config");
    let config = configured(root, file.map(|(_, file)| *file))?;
    let runtime = tokio::runtime::Builder::new_current_thread().build();
    runtime
        .map_err(refused)?
        .block_on(run(root, &config, has("--remove"), has("--dry-run")))
}

async fn run(root: &Path, config: &Config, remove: bool, dry: bool) -> Result<String, Stopped> {
    let paths = walk::files(root, config);
    let files = Directory::new(root);
    let project = Project {
        config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let made = project::pseudo(&project, remove, &SystemClock).await;
    let made = made.map_err(refused)?;
    let said = said(&made, config, dry);
    if dry {
        return Ok(said);
    }
    written(made, &files, said).await
}

/// Writes `made` through `files`, and answers what there is to say of it,
/// `said`.
pub(crate) async fn written(
    made: Pseudo,
    files: &Directory,
    said: String,
) -> Result<String, Stopped> {
    let left = made.write(files).await;
    if left.is_empty() {
        return Ok(said);
    }
    let left = left.iter().map(|(path, why)| format!("{path}: {why}"));
    let left: Vec<String> = left.collect();
    Err(refused(format!(
        "not all of it was written: {}",
        left.join("; ")
    )))
}

/// What there is to say of `made`, which is not written where it is only
/// looked at, `dry`.
fn said(made: &Pseudo, config: &Config, dry: bool) -> String {
    let (wrote, removed) = if dry {
        ("Would write", "Would remove")
    } else {
        ("Wrote", "Removed")
    };
    let mut said = String::new();
    for file in &made.files {
        let _ = writeln!(said, "{wrote} {}", Shown(&file.path));
    }
    for (path, _) in &made.gone {
        let _ = writeln!(said, "{removed} {}", Shown(path));
    }
    said.push_str(&left_out(made));
    let _ = write!(
        said,
        "`{}`: {} written, {} as they were, {} removed; {} in them, {} left out.",
        config.pseudo.locale,
        counted(made.files.len(), "catalog"),
        made.same,
        made.gone.len(),
        counted(made.messages, "message"),
        made.passed.len(),
    );
    said.push_str(&ignoring(made));
    said
}

/// Each message and each catalog of `made` that is left out, and why.
pub(crate) fn left_out(made: &Pseudo) -> String {
    let mut said = String::new();
    for passed in &made.passed {
        // A name with a line break in it must not start a line of its own.
        let (path, key) = (Shown(&passed.path), Shown(passed.key.as_str()));
        let _ = writeln!(said, "{path}: `{key}` is left out: {}", passed.why);
    }
    for note in &made.notes {
        let _ = writeln!(said, "{}: {}", Shown(&note.path), note.what);
    }
    said
}

/// What git is to leave out, the first time there is any of it.
pub(crate) fn ignoring(made: &Pseudo) -> String {
    if !made.is_first() || made.files.is_empty() {
        return String::new();
    }
    format!(
        "\n\nIt is made anew from the source at any time, and is no translation. So that git \
         leaves it out,\nadd this to .gitignore:\n\n{}",
        made.ignored.join("\n")
    )
}

/// `count` of `what`, in as many words.
pub(crate) fn counted(count: usize, what: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {what}{plural}")
}
