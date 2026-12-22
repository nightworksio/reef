//! The source catalogs of a project, read from its files.

use std::fmt;

use reef_formats::{File, format, places};
use reef_model::{Catalog, FormatId, Project};

/// A file of a source catalog that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    /// The file, from the project's root.
    pub path: String,
    /// Why not.
    pub why: String,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.why)
    }
}

impl std::error::Error for Unreadable {}

/// The catalogs in the source language of the project's catalogs in
/// `formats`, each with its format, in the order of their files.
///
/// `files` are the project's files, from its root with `/` between the parts,
/// and `read` gives what one holds. Only the files in the source language are
/// read, and XLIFF's of every language, which hold the source's texts too.
///
/// # Errors
///
/// The first file that cannot be read, or that is not in its format.
pub fn sources(
    project: &Project,
    formats: &[FormatId],
    files: &[String],
    read: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Vec<(FormatId, Catalog)>, Unreadable> {
    let mut found = Vec::new();
    for catalog in &project.catalogs {
        let Some(reader) = format(catalog.format).filter(|_| formats.contains(&catalog.format))
        else {
            continue;
        };
        for place in places(project, catalog, files) {
            if place.locale != project.source && catalog.format != FormatId::Xliff {
                continue;
            }
            let unreadable = |why: String| Unreadable {
                path: place.path.clone(),
                why,
            };
            let text = read(&place.path).map_err(unreadable)?;
            let file = File {
                files: catalog,
                place: &place,
                source: &project.source,
                text: &text,
            };
            let read = reader
                .read(&file)
                .map_err(|error| unreadable(error.to_string()))?;
            found.extend(
                read.into_iter()
                    .filter(|catalog| catalog.locale == project.source)
                    .map(|read| (catalog.format, read)),
            );
        }
    }
    found.sort_by(|(_, one), (_, other)| one.path.cmp(&other.path));
    Ok(found)
}
