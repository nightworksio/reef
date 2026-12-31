//! The `reef.toml` of a project that has none yet.

use std::collections::{BTreeMap, BTreeSet};

use lunarlight_glob::Glob;
use reef_model::{FormatId, Listing, Locale, module_namespace};
use serde::Serialize;
use serde_json::Value;

use crate::config::Framework;
use crate::providers::{is_provider, normal, registered};

/// The directories apps keep their catalogs in, by language, in any case: a
/// module of nwidart's may have `Lang`.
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

/// What `reef init` writes, and what it is not sure of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Init {
    /// The `reef.toml`.
    pub toml: String,
    /// The `[[catalog]]`s of a module whose namespace is a guess from its
    /// directory, as no service provider was found to say it: the path of
    /// each, and the namespace its keys get. Where its provider registers
    /// another, that goes in its `namespace`.
    pub guessed: Vec<(String, String)>,
    /// The paths of the catalogs that were found in other languages and not in
    /// the source language, and so are in no `[[catalog]]`: there is nothing to
    /// hold them to. A framework's own texts are often such, as Laravel's, whose
    /// English is in `vendor/`.
    pub unsourced: Vec<String>,
}

/// The `reef.toml` for a project with these `files`, named from its root with
/// `/` between the parts. `read` answers what a file holds, and is asked for
/// manifests, String Catalogs and Laravel's service providers alone.
///
/// A catalog that has no file in the source language is not written: nothing
/// of it could be checked ([`Init::unsourced`]).
///
/// A module's catalog gets the namespace its service provider gives
/// `loadTranslationsFrom`, where the provider's code says it without being
/// run: with a text, `__DIR__`, Laravel's helpers for paths, nwidart's
/// `module_path` and the properties of the provider.
///
/// # Errors
///
/// When it cannot be written as TOML.
pub fn init(
    files: &[String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Init, toml::ser::Error> {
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
    let providers = files.iter().filter(|file| is_provider(file));
    let registered: Vec<(String, String)> = providers
        .filter_map(|file| Some(registered(file, &read(file)?)))
        .flatten()
        .collect();
    let (written, guessed, unsourced) = found.written(frameworks, &registered);
    Ok(Init {
        toml: toml::to_string(&written)?,
        guessed,
        unsourced,
    })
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
    /// The parts of each path, by the format of the files it leads to, and
    /// the languages of those.
    paths: BTreeMap<Path, BTreeSet<Locale>>,
    locales: BTreeSet<Locale>,
    /// The source language, where a file says it.
    source: Option<Locale>,
    /// The documents in no directory of a language and with none in their
    /// names, and Android's texts of no language, which may be the sources of
    /// those that are.
    documents: Vec<String>,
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
            "php" => by_directory(directories, &["lang"], extension, &locale)
                .or_else(|| vendor(directories, extension))
                .map(|at| (FormatId::LaravelPhp, at)),
            "txt" if directories.contains(&"fastlane") => {
                let listing = Listing::of(file);
                let named = |name: &str| listing.locales(name).into_iter().next().filter(known);
                by_directory(directories, &["metadata", "android"], extension, &named)
                    .map(|at| (FormatId::Fastlane, at))
            }
            "md" | "mdx" | "mjml" => {
                let format = if extension == "mjml" {
                    FormatId::Email
                } else {
                    FormatId::Markdown
                };
                let placed = document(directories, stem, extension);
                if placed.is_none() {
                    self.documents.push(file.to_owned());
                }
                placed.map(|at| (format, at))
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
                    .is_some_and(|last| is_one(last, catalogs));
                by_directory(directories, catalogs, extension, &locale)
                    .or_else(|| here.then(|| by_name(directories, stem, extension))?)
                    .and_then(|at| Some((format?, at)))
            }
            "toml" if is_lunarlight(directories, name, read) => {
                by_name(directories, stem, extension).map(|at| (FormatId::Lunarlight, at))
            }
            "xml" if name == "strings.xml" => {
                if directories.last() == Some(&"values") {
                    self.documents.push(file.to_owned());
                }
                android(directories).map(|at| (FormatId::Android, at))
            }
            "xcstrings" => {
                self.string_catalog(&read(file).unwrap_or_default());
                let mut path = owned(directories);
                path.push("*.xcstrings".to_owned());
                self.paths.entry((FormatId::Xcstrings, path)).or_default();
                None
            }
            _ => None,
        };
        if let Some((format, (locale, path))) = placed {
            let languages = self.paths.entry((format, path)).or_default();
            // A store has a folder of its own for some languages: `en-US` has
            // the `en` of the project, and is `en-US` to one that has that.
            if format == FormatId::Fastlane {
                let listing = Listing::of(file);
                let folders = directories.iter().map(|name| listing.locales(name));
                let folder = folders.into_iter().find(|named| named.contains(&locale));
                languages.extend(folder.into_iter().flatten());
            }
            languages.insert(locale.clone());
            self.locales.insert(locale);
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

    /// What is written, the catalogs whose namespace is guessed, and those that
    /// are left out as nothing of the source language is in them.
    /// `registered` is the namespace of each directory a service provider
    /// loads catalogs from.
    fn written(
        mut self,
        frameworks: BTreeSet<Framework>,
        registered: &[(String, String)],
    ) -> (Written, Vec<(String, String)>, Vec<String>) {
        let paths = std::mem::take(&mut self.paths).into_iter();
        let named = paths.map(|(path, languages)| {
            let naming = naming(&path, registered);
            (path, Led { naming, languages })
        });
        let catalogs: Vec<(WrittenCatalog, Led)> = merged(named.collect())
            .into_iter()
            .map(|((format, parts), led)| {
                let path = parts.join("/");
                let source = match format {
                    FormatId::Android => Some(path.replace("values-{locale}", "values")),
                    FormatId::Markdown | FormatId::Email => {
                        sources(&parts, &self.documents).map(|source| source.join("/"))
                    }
                    _ => None,
                };
                let namespace = match &led.naming {
                    Naming::Registered(namespace) => Some(namespace.clone()),
                    Naming::Directory | Naming::Guessed(_) => None,
                };
                let written = WrittenCatalog {
                    format,
                    path,
                    source,
                    namespace,
                };
                (written, led)
            })
            .collect();
        // Most projects write their texts in English first. Where one does
        // not, whoever runs `reef init` sees it in the first lines. Documents
        // whose sources are in no language's directory are in none of the
        // languages found, so those are English too.
        let english = |locale: &&Locale| locale.language() == Some("en");
        let elsewhere = catalogs
            .iter()
            .any(|(catalog, _)| catalog.source.is_some() && catalog.format != FormatId::Android);
        let source = self.source.take();
        let source = source
            .or_else(|| self.locales.iter().find(english).cloned())
            .or_else(|| self.locales.first().filter(|_| !elsewhere).cloned())
            .map_or_else(|| "en".to_owned(), |locale| locale.to_string());
        let (sourced, unsourced): (Vec<_>, Vec<_>) = catalogs
            .into_iter()
            .partition(|(catalog, led)| self.has_source(catalog, led, &source));
        let unsourced = unsourced.into_iter().map(|(catalog, _)| catalog.path);
        let mut guessed = Vec::new();
        let mut catalog = Vec::new();
        for (written, led) in sourced {
            if let Naming::Guessed(namespace) = led.naming {
                guessed.push((written.path.clone(), namespace));
            }
            catalog.push(written);
        }
        let locales = self.locales.iter().map(ToString::to_string);
        let written = Written {
            project: WrittenProject {
                locales: locales.filter(|locale| *locale != source).collect(),
                source,
            },
            catalog,
            scan: (!frameworks.is_empty()).then_some(WrittenScan { frameworks }),
        };
        (written, guessed, unsourced.collect())
    }

    /// Whether a file of `catalog`, whose files have the languages of `led`, is
    /// in the `source` language, or where it says its source is.
    fn has_source(&self, catalog: &WrittenCatalog, led: &Led, source: &str) -> bool {
        // A String Catalog holds every language.
        let every = catalog.format == FormatId::Xcstrings;
        let elsewhere = || {
            let glob = Glob::new(catalog.source.as_deref()?).ok()?;
            let mut files = self.documents.iter();
            files.find(|file| glob.matches(file))
        };
        every
            || led.languages.iter().any(|locale| locale.as_str() == source)
            || elsewhere().is_some()
    }
}

/// The format of a catalog's files, and the parts of the path to them.
type Path = (FormatId, Vec<String>);

/// How a catalog's namespace is known.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Naming {
    /// Its directory says it, or it has none.
    Directory,
    /// A service provider loads it under this, which its directory does not
    /// say.
    Registered(String),
    /// Its directory says this, and no service provider was found to.
    Guessed(String),
}

/// What is known of the files a path leads to.
#[derive(Debug, Clone)]
struct Led {
    naming: Naming,
    /// The languages of them.
    languages: BTreeSet<Locale>,
}

/// How the namespace of the catalog at `path` is known, of those `registered`
/// by a directory.
fn naming((format, parts): &Path, registered: &[(String, String)]) -> Naming {
    let Some(at) = parts.iter().position(|part| part == "{locale}") else {
        return Naming::Directory;
    };
    let directory = parts.get(..at).unwrap_or_default().join("/");
    let guessed = module_namespace(&directory);
    let directory = normal(&directory).unwrap_or_default();
    let found = registered
        .iter()
        .find(|(registered, _)| registered.eq_ignore_ascii_case(&directory));
    // Laravel looks for a package's own in the directory of its namespace.
    let package = directory.rsplit('/').nth(1) == Some("vendor");
    match (found, guessed) {
        _ if *format != FormatId::LaravelPhp || package => Naming::Directory,
        (Some((_, namespace)), guessed) if guessed.as_ref() != Some(namespace) => {
            Naming::Registered(namespace.clone())
        }
        (None, Some(guessed)) => Naming::Guessed(guessed),
        _ => Naming::Directory,
    }
}

/// `paths`, with those that differ in one directory written as one with a `*`
/// there. Only those their directories name are: one `*` would take in a
/// catalog with a namespace of its own, or one that may need it.
fn merged(mut paths: BTreeMap<Path, Led>) -> BTreeMap<Path, Led> {
    let longest = paths
        .keys()
        .map(|(_, parts)| parts.len())
        .max()
        .unwrap_or_default();
    for at in 0..longest {
        let mut alike: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for ((format, parts), led) in paths {
            let mut wide = parts.clone();
            // Not the file's name: the language may be in it.
            if let Some(directory) = wide.split_last_mut().and_then(|(_, them)| them.get_mut(at)) {
                "*".clone_into(directory);
            }
            alike
                .entry((format, wide))
                .or_default()
                .push(((format, parts), led));
        }
        paths = alike
            .into_iter()
            .flat_map(|(wide, narrow)| {
                let plain = narrow
                    .iter()
                    .all(|(_, led)| led.naming == Naming::Directory);
                if narrow.len() > 1 && plain {
                    let languages = narrow.into_iter().flat_map(|(_, led)| led.languages);
                    let led = Led {
                        naming: Naming::Directory,
                        languages: languages.collect(),
                    };
                    vec![(wide, led)]
                } else {
                    narrow
                }
            })
            .collect();
    }
    paths
}

/// A language, and the path that leads to its file and to its like.
type Place = (Locale, Vec<String>);

/// Whether `directory` is one of `named`, in any case.
fn is_one(directory: &str, named: &[&str]) -> bool {
    named
        .iter()
        .any(|name| directory.eq_ignore_ascii_case(name))
}

/// Whether the file `name` in `directories` is a language's of a Lunarlight
/// crate: in `messages/`, beside the `catalog.toml` that says what every id
/// starts with.
fn is_lunarlight(directories: &[&str], name: &str, read: &dyn Fn(&str) -> Option<String>) -> bool {
    const SETTINGS: &str = "catalog.toml";
    let settings = || read(&format!("{}/{SETTINGS}", directories.join("/")));
    let is_prefix = |line: &str| {
        line.split_once('=')
            .is_some_and(|(key, _)| key.trim() == "prefix")
    };
    directories.last() == Some(&"messages")
        && name != SETTINGS
        && settings().is_some_and(|text| text.lines().any(is_prefix))
}

/// The place of a file under the directory of its language, which is in one
/// of `parents`. `named` reads a directory's name as a language.
fn by_directory(
    directories: &[&str],
    parents: &[&str],
    extension: &str,
    named: &dyn Fn(&str) -> Option<Locale>,
) -> Option<Place> {
    let (at, locale) = directories
        .windows(2)
        .enumerate()
        .find_map(|(at, pair)| match pair {
            [parent, name] if is_one(parent, parents) => Some((at + 1, named(name)?)),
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
        [name] => is_one(name, &["lang"]),
        [.., parent, name] => is_one(name, &["lang"]) && is_one(parent, &["resources"]),
        [] => false,
    }
}

/// The language a file or directory is named after. Three letters are not
/// taken as one: `app`, `lib` and `src` are languages too.
fn locale(name: &str) -> Option<Locale> {
    reef_model::spelled(name).filter(|locale| {
        locale
            .language()
            .is_some_and(|language| language.len() == 2)
            && known(locale)
    })
}

/// Whether every subtag of `locale` is in the registry, and it is no test
/// language, as `reef pseudo` and others write.
fn known(locale: &Locale) -> bool {
    locale.validate().is_ok() && locale.region() != Some(crate::pseudo::REGION)
}

/// Where Docusaurus keeps the translations of a plugin's documents, and the
/// directory of their sources.
const DOCUSAURUS: [(&str, &str); 2] = [
    ("docusaurus-plugin-content-docs/current", "docs"),
    ("docusaurus-plugin-content-blog", "blog"),
];

/// The place of a document: under the directory of its language, with every
/// directory below it, or with its language before its extension.
fn document(directories: &[&str], stem: &str, extension: &str) -> Option<Place> {
    let file = format!("*.{extension}");
    let language = directories
        .iter()
        .enumerate()
        .find_map(|(at, name)| Some((at, locale(name)?)));
    if let Some((at, language)) = language {
        let (before, after) = directories.split_at(at);
        let mut path = owned(before);
        path.push("{locale}".to_owned());
        let rest = after.get(1..).unwrap_or_default().join("/");
        path.extend(
            DOCUSAURUS
                .iter()
                .find(|(plugin, _)| rest.starts_with(plugin))
                .map(|(plugin, _)| (*plugin).to_owned()),
        );
        path.extend(["**".to_owned(), file]);
        return Some((language, path));
    }
    let (_, name) = stem.rsplit_once('.')?;
    let mut path = owned(directories);
    path.push(format!("*.{{locale}}.{extension}"));
    Some((locale(name)?, path))
}

/// Where the sources of the documents at `path` are, if they are elsewhere:
/// beside them for a language before the extension, in Docusaurus's own
/// directory, or around the directories of the languages.
fn sources(parts: &[String], documents: &[String]) -> Option<Vec<String>> {
    let (file, directories) = parts.split_last()?;
    if let Some(extension) = file.strip_prefix("*.{locale}.") {
        let mut source = directories.to_vec();
        source.push(format!("*.{extension}"));
        return Some(source);
    }
    let at = directories.iter().position(|part| part == "{locale}")?;
    let (before, after) = directories.split_at(at);
    let mut source = before.to_vec();
    let docusaurus = after.get(1..).unwrap_or_default().join("/");
    if let Some((_, directory)) = DOCUSAURUS
        .iter()
        .find(|(plugin, _)| docusaurus.starts_with(plugin))
    {
        source.pop();
        source.push((*directory).to_owned());
    } else {
        let under = before
            .iter()
            .fold(String::new(), |under, part| under + part + "/");
        let extension = file.trim_start_matches('*');
        documents
            .iter()
            .find(|document| document.starts_with(&under) && document.ends_with(extension))?;
    }
    source.extend(["**".to_owned(), file.clone()]);
    Some(source)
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
    #[serde(skip_serializing_if = "Option::is_none")]
    namespace: Option<String>,
}

#[derive(Serialize)]
struct WrittenScan {
    frameworks: BTreeSet<Framework>,
}
