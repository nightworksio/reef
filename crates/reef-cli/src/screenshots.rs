//! `reef screenshots`: a picture of each text in the running app.
//!
//! `--mark` writes the source's texts in the place of the test language, each
//! with a number around it that no page shows. The app is run in that
//! language, and a run without `--mark` visits the pages of `[screenshots]`
//! with a browser of this machine, by `lunarlight-shots`, and keeps the
//! picture of each text it finds.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use lunarlight_clock::SystemClock;
use lunarlight_files_std::Directory;
use lunarlight_rand::{Random, SystemRandom};
use lunarlight_shots::{Host, MANIFEST};
use lunarlight_shown::Shown;
use reef_config::{Config, Screenshots};
use reef_engines::project::{self, Pictures, Project, Taken};
use reef_model::Key;
use serde::Deserialize;

use crate::server::{Stopped, configured, options, refused};
use crate::translate::Environment;
use crate::walk;

/// How it is used.
pub(crate) const USAGE: &str = "reef screenshots [--config <file>] [--mark]";

/// The most texts without a picture that are named.
const MOST_NAMED: usize = 20;

/// What a browser's run came to: its exit code, and what it said.
type Browsed = (u8, String);

/// What runs the browser, with the arguments of `lunarlight-shots`.
type Browse = dyn Fn(&[String], &Environment) -> Browsed;

/// The run of a browser of this machine.
pub(crate) fn browse(arguments: &[String], environment: &Environment) -> Browsed {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let temp = std::env::temp_dir();
    let host = Host {
        path: OsStr::new(environment.get("PATH").unwrap_or_default()),
        temp: &temp,
        variable: &|name| environment.get(name).map(str::to_owned),
    };
    let code = lunarlight_shots::run(arguments, host, &mut out, &mut err);
    out.extend(err);
    (code, String::from_utf8_lossy(&out).into_owned())
}

/// What the browser's run says it shot.
#[derive(Deserialize)]
struct Manifest {
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    index: usize,
    #[serde(default)]
    texts: Vec<Text>,
}

#[derive(Deserialize)]
struct Text {
    name: String,
    whole: bool,
    /// The picture's file, where one was taken.
    file: Option<String>,
}

/// Marks the texts of the project at `root`, or takes their pictures with
/// `browse`, and answers what there is to say about it.
pub(crate) fn screenshots(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
    browse: &Browse,
) -> Result<String, Stopped> {
    let given = options(arguments, &["--config"], &["--mark"]);
    let given = given.map_err(|why| Stopped::Usage(why, USAGE))?;
    let file = given.iter().rfind(|(name, _)| *name == "--config");
    let config = configured(root, file.map(|(_, file)| *file))?;
    let runtime = tokio::runtime::Builder::new_current_thread().build();
    let runtime = runtime.map_err(refused)?;
    if given.iter().any(|(name, _)| *name == "--mark") {
        return runtime.block_on(mark(root, &config));
    }
    let files = Directory::new(root);
    let keys = runtime.block_on(project::marks(&files)).map_err(refused)?;
    let shots = Shots::new().map_err(refused)?;
    let settings = &config.screenshots;
    let arguments = shots.arguments(root, settings).map_err(refused)?;
    let (code, said) = browse(&arguments, environment);
    let taken = shots.taken(settings, &keys);
    let taken = taken.map_err(|why| refused(format!("{why}\n{said}")))?;
    // Where a page was not visited, its texts keep the pictures they had.
    let every = code == lunarlight_shots::SHOT;
    let kept = runtime.block_on(Pictures::keep(&files, taken, every));
    let report = report(&kept.map_err(refused)?, &keys);
    if every {
        Ok(report)
    } else {
        Err(refused(format!(
            "not every page was shot.\n{said}\n{report}"
        )))
    }
}

/// Writes the marked texts, and says how to go on.
async fn mark(root: &Path, config: &Config) -> Result<String, Stopped> {
    let paths = walk::files(root, config);
    let files = Directory::new(root);
    let project = Project {
        config,
        files: &files,
        paths: &paths,
        code: None,
    };
    let made = project::marked(&project, &SystemClock).await;
    let made = made.map_err(refused)?;
    let mut said = String::new();
    for file in &made.files {
        let _ = writeln!(said, "Wrote {}", Shown(&file.path));
    }
    for passed in &made.passed {
        let (path, key) = (Shown(&passed.path), Shown(passed.key.as_str()));
        let _ = writeln!(said, "{path}: `{key}` is not marked: {}", passed.why);
    }
    for note in &made.notes {
        let _ = writeln!(said, "{}: {}", Shown(&note.path), note.what);
    }
    let _ = write!(
        said,
        "{} texts are marked. Run the app in `{}`, then `reef screenshots`. After that, \
         `reef pseudo --remove` takes them away.",
        made.messages, config.pseudo.locale,
    );
    if made.is_first() && !made.files.is_empty() {
        let _ = write!(
            said,
            "\n\nSo that git leaves them out, add this to .gitignore:\n\n{}",
            made.ignored.join("\n")
        );
    }
    let left = made.write(&files).await;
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

/// Which texts have a picture, and which have none.
fn report(kept: &Pictures, keys: &[Key]) -> String {
    let without: Vec<&Key> = keys.iter().filter(|key| kept.of(key).is_none()).collect();
    let mut said = format!(
        "{} of {} texts have a picture.",
        keys.len() - without.len(),
        keys.len()
    );
    if !without.is_empty() {
        said.push_str(" On no page that was visited:");
        for key in without.iter().take(MOST_NAMED) {
            let _ = write!(said, "\n  {}", Shown(key.as_str()));
        }
        if let Some(more) = without
            .len()
            .checked_sub(MOST_NAMED)
            .filter(|more| *more > 0)
        {
            let _ = write!(said, "\n  and {more} more");
        }
    }
    said
}

/// Where the browser's run writes, which goes with it: a whole page is shot
/// too, and is kept by nobody. The pages may be of somebody signed in, and the
/// system's temporary directory is everybody's: only its owner reads it, and one
/// that stands there already is never used.
struct Shots(PathBuf);

impl Shots {
    fn new() -> Result<Self, String> {
        let mut drawn = [0; 8];
        let filled = SystemRandom.fill(&mut drawn);
        filled.map_err(|error| format!("the pictures have no place to go: {error}"))?;
        let name = format!("reef-screenshots-{:016x}", u64::from_ne_bytes(drawn));
        Self::at(std::env::temp_dir().join(name))
    }

    /// The directory at `path`, made now, which nothing stands at.
    fn at(path: PathBuf) -> Result<Self, String> {
        let mut making = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut making, 0o700);
        let made = making.create(&path);
        made.map_err(|error| format!("the pictures have no place to go: {error}"))?;
        Ok(Self(path))
    }

    /// The arguments of `lunarlight-shots` that `settings` of the project at
    /// `root` come to.
    fn arguments(&self, root: &Path, settings: &Screenshots) -> Result<Vec<String>, String> {
        let base = settings.base_url.as_deref().ok_or(
            "it is not said where the app runs; write `base_url = \"http://127.0.0.1:8000\"` in \
             `[screenshots]`",
        )?;
        let margin = settings.margin.to_string();
        let mut arguments: Vec<String> = [
            "--out",
            &self.0.to_string_lossy(),
            "--browser",
            &settings.browser,
            "--viewport",
            &settings.viewport,
            "--texts",
            &margin,
        ]
        .map(str::to_owned)
        .to_vec();
        if let Some(steps) = &settings.steps {
            let steps = root.join(steps).to_string_lossy().into_owned();
            arguments.extend(["--steps".to_owned(), steps]);
        }
        let base = base.trim_end_matches('/');
        arguments.extend(settings.pages.iter().map(|page| format!("{base}{page}")));
        Ok(arguments)
    }

    /// The pictures the run took, by the `keys` of their numbers.
    fn taken(&self, settings: &Screenshots, keys: &[Key]) -> Result<Vec<Taken>, String> {
        let manifest = fs::read(self.0.join(MANIFEST));
        let manifest = manifest.map_err(|_| "no page was shot".to_owned())?;
        let manifest: Manifest = serde_json::from_slice(&manifest)
            .map_err(|error| format!("what was shot cannot be read: {error}"))?;
        let mut taken = Vec::new();
        for page in manifest.pages {
            let path = settings.pages.get(page.index).cloned().unwrap_or_default();
            for text in page.texts {
                // A number of another run's marks, or a name of another's.
                let number = text.name.parse::<usize>().ok();
                let key = number.and_then(|number| keys.get(number.checked_sub(1)?));
                let (Some(key), Some(file)) = (key, text.file) else {
                    continue;
                };
                if Path::new(&file).file_name() != Some(OsStr::new(&file)) {
                    return Err(format!("{file} is no picture of this run"));
                }
                let png = fs::read(self.0.join(&file))
                    .map_err(|error| format!("{file} cannot be read: {error}"))?;
                taken.push(Taken {
                    key: key.clone(),
                    page: path.clone(),
                    whole: text.whole,
                    png,
                });
            }
        }
        Ok(taken)
    }
}

impl Drop for Shots {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests;
