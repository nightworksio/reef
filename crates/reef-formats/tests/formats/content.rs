//! Reading and writing one file of a document, a template or a listing.

use reef_formats::{Change, Error, File, Format, places};
use reef_model::{CatalogFiles, Entry, FormatId, Key, Locale, Message, Project, Syntax, Variant};

/// A project in English, translated into Dutch and Brazilian Portuguese.
pub(crate) fn project() -> Project {
    Project {
        source: locale("en"),
        locales: vec![locale("nl"), locale("pt-BR")],
        catalogs: vec![],
        roots: vec![],
    }
}

pub(crate) fn locale(tag: &str) -> Locale {
    tag.parse().expect("it is a tag")
}

/// The files of a `format` at `path`.
pub(crate) fn catalog(format: FormatId, path: &str) -> CatalogFiles {
    CatalogFiles {
        format,
        path: path.to_owned(),
        source: None,
        syntax: Syntax::Plain,
        front_matter: vec![],
        states: None,
        namespace: None,
    }
}

/// What `then` answers for the file at `path` of `files`, which holds `text`.
pub(crate) fn file<T>(
    files: &CatalogFiles,
    path: &str,
    text: &str,
    then: impl FnOnce(&dyn Format, &File<'_>) -> T,
) -> T {
    let project = project();
    let places = places(&project, files, &[path.to_owned()]);
    let place = places.first().expect("the path is one of the catalog's");
    let format = reef_formats::format(files.format).expect("it is a format");
    then(
        format,
        &File {
            files,
            place,
            source: &project.source,
            text,
        },
    )
}

/// The key and text of each message of the file.
pub(crate) fn messages(
    files: &CatalogFiles,
    path: &str,
    text: &str,
) -> Result<Vec<(String, String)>, Error> {
    let catalogs = file(files, path, text, |format, file| format.read(file))?;
    Ok(catalogs
        .iter()
        .flat_map(|catalog| &catalog.entries)
        .map(|entry| {
            let [variant] = entry.message.variants.as_slice() else {
                panic!("{} has variants", entry.key.as_str());
            };
            (entry.key.as_str().to_owned(), variant.text.clone())
        })
        .collect())
}

/// [`messages`], where it must be read.
pub(crate) fn read(files: &CatalogFiles, path: &str, text: &str) -> Vec<(String, String)> {
    messages(files, path, text).expect("it is read")
}

/// The file's language.
pub(crate) fn language(files: &CatalogFiles, path: &str) -> Locale {
    file(files, path, "", |_, file| file.place.locale.clone())
}

/// The file with each of `texts` put in its language.
pub(crate) fn put(
    files: &CatalogFiles,
    path: &str,
    text: &str,
    texts: &[(&str, &str)],
) -> Result<String, Error> {
    let locale = language(files, path);
    let changes: Vec<Change> = texts
        .iter()
        .map(|(key, text)| Change::Put {
            locale: locale.clone(),
            entry: entry(key, text),
        })
        .collect();
    write(files, path, text, &changes)
}

/// The file with `changes` made.
pub(crate) fn write(
    files: &CatalogFiles,
    path: &str,
    text: &str,
    changes: &[Change],
) -> Result<String, Error> {
    file(files, path, text, |format, file| {
        format.write(file, changes)
    })
}

pub(crate) fn entry(key: &str, text: &str) -> Entry {
    Entry {
        key: Key::new(key),
        message: Message::new(Syntax::Plain, text),
        description: None,
        state: None,
        references: Vec::new(),
    }
}

/// An entry with two texts, which no document holds.
pub(crate) fn variants(key: &str) -> Entry {
    let mut entry = entry(key, "a");
    entry.message.variants.push(Variant {
        when: vec![],
        text: "b".to_owned(),
    });
    entry
}

/// Why the change of `key` was refused.
pub(crate) fn refused(result: Result<String, Error>, key: &str) -> String {
    match result {
        Err(Error::Refused { key: refused, why }) if refused.as_str() == key => why,
        other => panic!("{key} is not refused: {other:?}"),
    }
}
