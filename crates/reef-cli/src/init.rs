//! `reef init`: a `reef.toml` for the project in a directory.

use std::error::Error;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;

/// Directories of what a project is built from or into, and not of the project.
const OTHERS: &[&str] = &["build", "dist", "node_modules", "target", "vendor"];

/// Writes `reef.toml` in `root`, and answers what there is to say about it.
/// One that is there stays as it is.
pub(crate) fn init(root: &Path) -> Result<String, Box<dyn Error>> {
    let mut files = Vec::new();
    list(root, "", &mut files);
    let text = reef_config::init(&files, &|file| fs::read_to_string(root.join(file)).ok())?;
    // `create_new` leaves no moment between looking for the file and writing it.
    let written = File::create_new(root.join("reef.toml"))
        .and_then(|mut file| file.write_all(text.as_bytes()));
    match written {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            Err("there is already a reef.toml here, and it is left as it was".into())
        }
        Err(error) => Err(format!("reef.toml cannot be written: {error}").into()),
        Ok(()) => Ok(format!(
            "{text}\nWritten to reef.toml. Check the source and the locales.\n\n\
             Reef keeps where each translation stands in .reef/state. So that git merges \
             it\nbetween branches, and Reef shows a key two branches moved as a conflict, \
             add\nthis to .gitattributes:\n\n{}",
            reef_workflow::GITATTRIBUTES.trim_end()
        )),
    }
}

/// Adds every file under `directory` to `files`, with `before` in front of its
/// name. Links are not followed, and what cannot be read is passed over.
fn list(directory: &Path, before: &str, files: &mut Vec<String>) {
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{before}{name}");
        if entry.file_type().is_ok_and(|kind| !kind.is_dir()) {
            files.push(path);
        } else if !name.starts_with('.') && !OTHERS.contains(&name.as_str()) {
            list(&entry.path(), &format!("{path}/"), files);
        }
    }
}
