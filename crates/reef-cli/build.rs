//! Writes the list of the editor's files the binary embeds: what `just
//! editor` built into `crates/reef-editor/dist`, or nothing where it built
//! nothing, as in every build that asks for no editor.

use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let here = env::var("CARGO_MANIFEST_DIR")?;
    let dist = Path::new(&here).join("../reef-editor/dist");
    println!("cargo::rerun-if-changed={}", dist.display());
    let mut files = Vec::new();
    // A checkout without the directory has no editor either.
    for entry in fs::read_dir(&dist).into_iter().flatten() {
        let entry = entry?;
        let path = entry.path().canonicalize()?.into_os_string().into_string();
        let name = entry.file_name().into_string();
        // Both are written into Rust, as the text each is.
        let (Ok(name), Ok(path)) = (name, path) else {
            return Err(format!("{} is not named in UTF-8", entry.path().display()).into());
        };
        if entry.file_type()?.is_file() && !name.starts_with('.') {
            files.push((name, path));
        }
    }
    files.sort();
    let mut list = String::from("&[\n");
    for (name, path) in &files {
        writeln!(list, "    ({name:?}, include_bytes!({path:?})),")?;
    }
    list.push_str("]\n");
    let out = Path::new(&env::var("OUT_DIR")?).join("editor.rs");
    Ok(fs::write(out, list)?)
}
