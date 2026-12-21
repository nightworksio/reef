//! Where a catalog's files are, and what their paths say.

use std::collections::BTreeMap;

use reef_model::{CatalogFiles, FormatId, Listing, Locale, Project, module_namespace, spelled};

/// What stands for something else in a path. `**/` is before `**`, which is
/// how it starts.
const WILD: [&str; 4] = [LOCALE, DIRECTORIES, "**", "*"];
const LOCALE: &str = "{locale}";
/// Any directories, or none.
const DIRECTORIES: &str = "**/";

/// One file of a `[[catalog]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The file, from the project's root, with `/` between its parts.
    pub path: String,
    /// The language its path says, as the project writes it. The source
    /// language when the path says none, as that of a String Catalog.
    pub locale: Locale,
    /// What each `*` and `**` of the catalog's path stands for, in turn.
    wild: Vec<String>,
}

/// The files of a `[[catalog]]` among `files`, which are named from the
/// project's root with `/` between the parts.
///
/// A language the project does not have is passed over, so `lang/vendor` is no
/// translation into Vendor.
#[must_use]
pub fn places(project: &Project, catalog: &CatalogFiles, files: &[String]) -> Vec<Place> {
    let locales: BTreeMap<Locale, &Locale> = std::iter::once(&project.source)
        .chain(&project.locales)
        .map(|locale| (locale.canonical(), locale))
        .collect();
    let place = |path: &String| {
        // A store names some languages its own way: `nl-NL` is the project's
        // `nl` where the store has no `nl`.
        let listing = (catalog.format == FormatId::Fastlane).then(|| Listing::of(path));
        let known = |name: &str| {
            let named = spelled(name)
                .into_iter()
                .chain(listing.iter().flat_map(|listing| listing.locales(name)));
            named
                .map(|locale| locale.canonical())
                .find_map(|locale| locales.get(&locale).copied())
        };
        // The translations first: a source's pattern may lead to them too, as
        // `docs/**/*.md` does to `docs/a.nl.md`.
        let patterns = [&catalog.path].into_iter().chain(&catalog.source);
        let found = patterns.into_iter().find_map(|pattern| {
            let (wilds, after) = wilds(pattern);
            found(&wilds, after, path, &|name| known(name).is_some())
        })?;
        let wild = found.iter().filter(|(wild, _)| *wild != LOCALE);
        Some(Place {
            path: path.clone(),
            locale: found
                .iter()
                .find(|(wild, _)| *wild == LOCALE)
                .and_then(|(_, name)| known(name))
                .unwrap_or(&project.source)
                .clone(),
            wild: wild.map(|(_, part)| (*part).to_owned()).collect(),
        })
    };
    files.iter().filter_map(place).collect()
}

impl Place {
    /// Where the same texts are in another language, into which the project
    /// is translated. The file need not be there yet.
    #[must_use]
    pub fn translated(&self, catalog: &CatalogFiles, locale: &Locale) -> String {
        let mut path = String::new();
        let mut parts = self.wild.iter();
        let (wilds, after) = wilds(&catalog.path);
        for (text, wild) in wilds {
            path.push_str(text);
            if wild == LOCALE {
                let spelled = match catalog.format {
                    FormatId::Fastlane => Listing::of(&self.path).spell(locale),
                    format => format.spell(locale),
                };
                path.push_str(&spelled);
            } else {
                path.extend(parts.next().map(String::as_str));
            }
        }
        path + after
    }

    /// The file within the directory of its language, without its extension:
    /// `auth` for `lang/en/auth.php`, and none for `lang/en.json`.
    #[must_use]
    pub fn group(&self) -> Option<&str> {
        let (_, file) = self.around_language()?;
        Some(file.rsplit_once('.').map_or(file, |(name, _)| name))
    }

    /// The module or the package whose catalog this is, by its directory:
    /// `tax` for `Modules/Tax/Resources/lang/en/page.php`, and `courier` for
    /// `lang/vendor/courier/en/mail.php`. See [`module_namespace`].
    #[must_use]
    pub fn module(&self) -> Option<String> {
        module_namespace(self.around_language()?.0)
    }

    /// What Laravel puts before `::` in the keys of this file of `catalog`:
    /// the namespace the catalog sets, or else [`module`](Self::module). It is
    /// the part before `::` in the namespace of `laravel-php`. Without it, the
    /// keys of two modules are the same.
    #[must_use]
    pub fn namespace(&self, catalog: &CatalogFiles) -> Option<String> {
        catalog.module(self.around_language().map_or("", |(before, _)| before))
    }

    /// What is before the directory of its language, and what is after it.
    fn around_language(&self) -> Option<(&str, &str)> {
        let locale = self.locale.canonical();
        let mut ends = self.path.rmatch_indices('/').map(|(at, _)| at);
        ends.find_map(|end| {
            let (directories, file) = (self.path.get(..end)?, self.path.get(end + 1..)?);
            let name = directories.rsplit('/').next()?;
            let is_language = spelled(name)?.canonical() == locale;
            is_language.then_some((directories.strip_suffix(name)?, file))
        })
    }
}

/// One of [`WILD`] in a pattern, after the text before it.
type Wild<'p> = (&'p str, &'static str);

/// Each of [`WILD`] in `pattern`, and the text after the last.
fn wilds(pattern: &str) -> (Vec<Wild<'_>>, &str) {
    let mut wilds = Vec::new();
    let mut rest = pattern;
    for (at, _) in pattern.match_indices(['{', '*']) {
        // None where it is in the one before: the second `*` of `**`.
        let here = rest.len().checked_sub(pattern.len() - at);
        let Some((text, here)) = here.and_then(|start| rest.split_at_checked(start)) else {
            continue;
        };
        let wild = WILD
            .into_iter()
            .find_map(|wild| Some((wild, here.strip_prefix(wild)?)));
        if let Some((wild, after)) = wild {
            wilds.push((text, wild));
            rest = after;
        }
    }
    (wilds, rest)
}

/// What each of `wilds`, with the text `last` after them, stands for in
/// `path`, if they lead there. Each is as short as those after it let it be.
fn found<'p>(
    wilds: &[Wild<'_>],
    last: &str,
    path: &'p str,
    known: &dyn Fn(&str) -> bool,
) -> Option<Vec<(&'static str, &'p str)>> {
    let Some(((text, wild), after)) = wilds.split_first() else {
        return (last == path).then(Vec::new);
    };
    let path = path.strip_prefix(text)?;
    let ends = path.char_indices().map(|(at, _)| at).chain([path.len()]);
    ends.map(|end| path.split_at(end))
        .filter(|(part, _)| match *wild {
            LOCALE => known(part),
            DIRECTORIES => part.is_empty() || part.ends_with('/'),
            "*" => !part.contains('/'),
            _ => true,
        })
        .find_map(|(part, rest)| {
            let mut parts = found(after, last, rest, known)?;
            parts.insert(0, (*wild, part));
            Some(parts)
        })
}
