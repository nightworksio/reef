//! Every file of a project.

use std::fs;
use std::path::Path;

/// Directories that hold what a project is built from or into, and never a
/// catalog of its own: they are not walked.
const PASSED: &[&str] = &["node_modules", "target"];

/// The path of every file under `root`, from it, with `/` between the parts,
/// in order. Links are not followed, a directory whose name starts with a
/// dot or that [`PASSED`] names is not walked, and what cannot be read is
/// passed over.
pub(crate) fn files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    walk(root, "", &mut files);
    files.sort();
    files
}

fn walk(directory: &Path, before: &str, files: &mut Vec<String>) {
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{before}{name}");
        let walked = !name.starts_with('.') && !PASSED.contains(&name.as_str());
        match entry.file_type() {
            Ok(kind) if kind.is_file() => files.push(path),
            Ok(kind) if kind.is_dir() && walked => walk(&entry.path(), &format!("{path}/"), files),
            _ => {}
        }
    }
}
