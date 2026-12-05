//! The `reef.toml` of a project that has none yet.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{FormatId, Locale};
use serde::Serialize;
use serde_json::Value;

use crate::config::Framework;

/// The directories apps keep their catalogs in, by language.
const CATALOG_DIRECTORIES: &[&str] = &[
    "lang",
    "locale",
    "locales",
    "i18n",
    "l10n",
    "messages",
    "po",
    "translations",
];

/// The dependencies that tell what a project shows text with.
const FRAMEWORKS: &[(&str, &str, &[Framework])] = &[
    (
        "composer.json",
        "\"laravel/framework\"",
        &[Framework::Laravel, Framework::Blade],
    ),
    ("package.json", "\"vue-i18n\"", &[Framework::VueI18n]),
    ("package.json", "\"@nuxtjs/i18n\"", &[Framework::VueI18n]),
    ("package.json", "\"i18next\"", &[Framework::I18next]),
    ("Cargo.toml", "rust-i18n", &[Framework::RustI18n]),
    ("Cargo.toml", "i18n-embed-fl", &[Framework::Fluent]),
];

/// The dependencies that show ICU messages.
const ICU: &[&str] = &["\"next-intl\"", "\"react-intl\"", "\"@formatjs/intl\""];

/// The `reef.toml` for a project with these `files`, named from its root with
/// `/` between the parts. `read` answers what a file holds, and is asked for
/// manifests and String Catalogs alone.
///
/// # Errors
///
/// When it cannot be written as TOML.
pub fn init(
    files: &[String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<String, toml::ser::Error> {
    let manifests = manifests(files, read);
    let has = |file: &str, needle: &str| {
        manifests
            .iter()
            .any(|(name, text)| *name == file && text.contains(needle))
    };
    let frameworks: BTreeSet<Framework> = FRAMEWORKS
        .iter()
        .filter(|(file, needle, _)| has(file, needle))
        .flat_map(|(_, _, frameworks)| *frameworks)
        .copied()
        .collect();
    let json = if frameworks.contains(&Framework::VueI18n) {
        Some(FormatId::VueI18n)
    } else if frameworks.contains(&Framework::I18next) {
        Some(FormatId::I18next)
    } else {
        ICU.iter()
            .any(|needle| has("package.json", needle))
            .then_some(FormatId::IcuJson)
    };
    let mut found = Found::default();
    for file in files {
        found.file(file, json, frameworks.contains(&Framework::Laravel), read);
    }
    toml::to_string(&found.written(frameworks))
}

/// What every manifest holds, by its file name.
fn manifests<'f>(
    files: &'f [String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Vec<(&'f str, String)> {
    let name = |file: &'f str| file.rsplit('/').next().unwrap_or(file);
    files
        .iter()
        .map(|file| (name(file), file))
        .filter(|(name, _)| FRAMEWORKS.iter().any(|(manifest, _, _)| manifest == name))
        .filter_map(|(name, file)| Some((name, read(file)?)))
        .collect()
}

/// The catalogs and the languages found so far.
#[derive(Default)]
struct Found {
    /// The parts of each path, by the format of the files it leads to.
    paths: BTreeSet<(FormatId, Vec<String>)>,
    locales: BTreeSet<Locale>,
    /// The source language, where a file says it.
    source: Option<Locale>,
}

impl Found {
    fn file(
        &mut self,
        file: &str,
        json: Option<FormatId>,
        laravel: bool,
        read: &dyn Fn(&str) -> Option<String>,
    ) {
        let parts: Vec<&str> = file.split('/').collect();
        let named = parts.split_last().and_then(|(name, directories)| {
            let (stem, extension) = name.rsplit_once('.')?;
            Some((directories, *name, stem, extension))
        });
        let Some((directories, name, stem, extension)) = named else {
            return;
        };
        let catalogs = CATALOG_DIRECTORIES;
        let placed = match extension {
            "php" => by_directory(directories, &["lang"], extension)
                .or_else(|| vendor(directories, extension))
                .map(|at| (FormatId::LaravelPhp, at)),
            "txt" if directories.contains(&"fastlane") => {
                by_directory(directories, &["metadata", "android"], extension)
                    .map(|at| (FormatId::Fastlane, at))
            }
            "json" if laravel && is_laravel_lang(directories) => {
                by_name(directories, stem, extension).map(|at| (FormatId::LaravelJson, at))
            }
            "json" | "po" | "xlf" | "xliff" | "arb" => {
                let format = match extension {
                    "json" => json,
                    "po" => Some(FormatId::Po),
                    "arb" => Some(FormatId::Arb),
                    _ => Some(FormatId::Xliff),
                };
                let here = directories
                    .last()
                    .is_some_and(|last| catalogs.contains(last));
                by_directory(directories, catalogs, extension)
                    .or_else(|| here.then(|| by_name(directories, stem, extension))?)
                    .and_then(|at| Some((format?, at)))
            }
            "xml" if name == "strings.xml" => {
                android(directories).map(|at| (FormatId::Android, at))
            }
            "xcstrings" => {
                self.string_catalog(&read(file).unwrap_or_default());
                let mut path = owned(directories);
                path.push("*.xcstrings".to_owned());
                self.paths.insert((FormatId::Xcstrings, path));
                None
            }
            _ => None,
        };
        if let Some((format, (locale, path))) = placed {
            self.locales.insert(locale);
            self.paths.insert((format, path));
        }
    }

    /// Takes the languages of a String Catalog, which holds them all.
    fn string_catalog(&mut self, text: &str) {
        let catalog: Value = serde_json::from_str(text).unwrap_or_default();
        let source = catalog.get("sourceLanguage").and_then(Value::as_str);
        self.source = source.and_then(locale).or(self.source.take());
        let strings = catalog.get("strings").and_then(Value::as_object);
        for string in strings.into_iter().flat_map(serde_json::Map::values) {
            let localizations = string.get("localizations").and_then(Value::as_object);
            let languages = localizations.into_iter().flat_map(serde_json::Map::keys);
            self.locales
                .extend(languages.filter_map(|language| locale(language)));
        }
    }

    fn written(mut self, frameworks: BTreeSet<Framework>) -> Written {
        // Most projects write their texts in English first. Where one does
        // not, whoever runs `reef init` sees it in the first lines.
        let english = |locale: &&Locale| locale.language() == Some("en");
        let source = self.source.take();
        let source = source
            .or_else(|| self.locales.iter().find(english).cloned())
            .or_else(|| self.locales.first().cloned())
            .map_or_else(|| "en".to_owned(), |locale| locale.to_string());
        let locales = self.locales.iter().map(ToString::to_string);
        Written {
            project: WrittenProject {
                locales: locales.filter(|locale| *locale != source).collect(),
                source,
            },
            catalog: merged(self.paths)
                .into_iter()
                .map(|(format, parts)| {
                    let path = parts.join("/");
                    WrittenCatalog {
                        source: (format == FormatId::Android)
                            .then(|| path.replace("values-{locale}", "values")),
                        format,
                        path,
                    }
                })
                .collect(),
            scan: (!frameworks.is_empty()).then_some(WrittenScan { frameworks }),
        }
    }
}

/// `paths`, with those that differ in one directory written as one with a `*`
/// there.
fn merged(mut paths: BTreeSet<(FormatId, Vec<String>)>) -> BTreeSet<(FormatId, Vec<String>)> {
    let longest = paths
        .iter()
        .map(|(_, parts)| parts.len())
        .max()
        .unwrap_or_default();
    for at in 0..longest {
        let mut alike: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (format, parts) in paths {
            let mut wide = parts.clone();
            // Not the file's name: the language may be in it.
            if let Some(directory) = wide.split_last_mut().and_then(|(_, them)| them.get_mut(at)) {
                "*".clone_into(directory);
            }
            alike
                .entry((format, wide))
                .or_default()
                .push((format, parts));
        }
        paths = alike
            .into_iter()
            .flat_map(|(wide, narrow)| if narrow.len() > 1 { vec![wide] } else { narrow })
            .collect();
    }
    paths
}

/// A language, and the path that leads to its file and to its like.
type Place = (Locale, Vec<String>);

/// The place of a file under the directory of its language, which is in one
/// of `parents`.
fn by_directory(directories: &[&str], parents: &[&str], extension: &str) -> Option<Place> {
    let (at, locale) = directories
        .windows(2)
        .enumerate()
        .find_map(|(at, pair)| match pair {
            [parent, name] if parents.contains(parent) => Some((at + 1, locale(name)?)),
            _ => None,
        })?;
    let mut path = owned(directories);
    path.splice(at..=at, ["{locale}".to_owned()]);
    path.push(format!("*.{extension}"));
    Some((locale, path))
}

/// The place of a file in which an app writes a package's texts its own way:
/// `lang/vendor/<package>/<language>/`.
fn vendor(directories: &[&str], extension: &str) -> Option<Place> {
    let [before @ .., "lang", "vendor", _, name] = directories else {
        return None;
    };
    let mut path = owned(before);
    path.extend(["lang", "vendor", "*", "{locale}"].map(str::to_owned));
    path.push(format!("*.{extension}"));
    Some((locale(name)?, path))
}

/// The place of a file whose name ends with its language: `nl`, `messages.nl`
/// or `app_pt_BR`.
fn by_name(directories: &[&str], stem: &str, extension: &str) -> Option<Place> {
    let starts = stem.match_indices(['.', '_']).map(|(at, _)| at + 1);
    let (before, locale) = [0]
        .into_iter()
        .chain(starts)
        .filter_map(|at| stem.split_at_checked(at))
        .find_map(|(before, name)| Some((before, locale(name)?)))?;
    let mut path = owned(directories);
    path.push(format!("{before}{{locale}}.{extension}"));
    Some((locale, path))
}

/// The place of Android's `strings.xml`. The one without a language is taken
/// as English, as Android's own tools do.
fn android(directories: &[&str]) -> Option<Place> {
    let (last, parents) = directories.split_last()?;
    let locale = match last.strip_prefix("values")? {
        "" => locale("en"),
        qualifier => locale(qualifier.strip_prefix('-')?),
    }?;
    let mut path = owned(parents);
    path.extend(["values-{locale}".to_owned(), "strings.xml".to_owned()]);
    Some((locale, path))
}

/// Whether Laravel looks for JSON in this directory. One of the front end may
/// have the same name.
fn is_laravel_lang(directories: &[&str]) -> bool {
    match directories {
        ["lang"] => true,
        [.., parent, "lang"] => parent.eq_ignore_ascii_case("resources"),
        _ => false,
    }
}

/// The language a file or directory is named after. Three letters are not
/// taken as one: `app`, `lib` and `src` are languages too.
fn locale(name: &str) -> Option<Locale> {
    let locale = reef_model::spelled(name)?;
    (locale.language()?.len() == 2 && locale.validate().is_ok()).then_some(locale)
}

fn owned(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

/// `reef.toml`, as far as `reef init` writes it.
#[derive(Serialize)]
struct Written {
    project: WrittenProject,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    catalog: Vec<WrittenCatalog>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scan: Option<WrittenScan>,
}

#[derive(Serialize)]
struct WrittenProject {
    source: String,
    locales: Vec<String>,
}

#[derive(Serialize)]
struct WrittenCatalog {
    format: FormatId,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
}

#[derive(Serialize)]
struct WrittenScan {
    frameworks: BTreeSet<Framework>,
}
