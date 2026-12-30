//! Every file of a project.

use std::fs;
use std::path::Path;

use reef_config::Config;
use reef_engines::project;

/// The path of every file under `root`, from it, with `/` between the parts,
/// in order. Links are not followed, a directory that is none of a project's
/// ([`project::is_walked`]) is not walked, and what cannot be read is passed
/// over. Those of the test language of `config` are left out: no
/// command but `reef pseudo`, which makes them, has anything to do with them.
pub(crate) fn files(root: &Path, config: &Config) -> Vec<String> {
    let mut files = Vec::new();
    walk(root, "", &mut files);
    files.sort();
    untested(root, config, files)
}

/// `files` of the project at `root` without those of its test language.
pub(crate) fn untested(root: &Path, config: &Config, files: Vec<String>) -> Vec<String> {
    project::untested(config, files, &|path| fs::read(root.join(path)).ok())
}

fn walk(directory: &Path, before: &str, files: &mut Vec<String>) {
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{before}{name}");
        let walked = project::is_walked(&name);
        match entry.file_type() {
            Ok(kind) if kind.is_file() => files.push(path),
            Ok(kind) if kind.is_dir() && walked => walk(&entry.path(), &format!("{path}/"), files),
            _ => {}
        }
    }
}
