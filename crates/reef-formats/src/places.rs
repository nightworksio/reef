//! Where a catalog's files are, and what their paths say.

use std::collections::BTreeMap;
use std::sync::Arc;

use lunarlight_glob::{Capture, Glob, Options, Wildcard};
use reef_model::{CatalogFiles, FormatId, Listing, Locale, Project, module_namespace, spelled};

/// What stands for the language in a path.
const LOCALE: &str = "{locale}";

/// One file of a `[[catalog]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The file, from the project's root, with `/` between its parts.
    pub path: String,
    /// The language its path says, as the project writes it. The source
    /// language when the path says none, as that of a String Catalog.
    pub locale: Locale,
    /// The pattern that led to it, with the language as the path spells it.
    pattern: String,
    /// What the wildcards of that stand for.
    open: Vec<String>,
    /// What the files its format reads with it hold, by their paths.
    beside: Arc<BTreeMap<String, String>>,
}

/// The files of a `[[catalog]]` among `files`, which are named from the
/// project's root with `/` between the parts.
///
/// A language the project does not have is passed over, so `lang/vendor` is no
/// translation into Vendor. A file that two catalogs of the project lead to is
/// of the one that says more of its path: `Modules/Tax/lang/{locale}/*.php`,
/// with a namespace of its own, takes it from `Modules/*/lang/{locale}/*.php`.
#[must_use]
pub fn places(project: &Project, catalog: &CatalogFiles, files: &[String]) -> Vec<Place> {
    let locales: BTreeMap<Locale, &Locale> = std::iter::once(&project.source)
        .chain(&project.locales)
        .map(|locale| (locale.canonical(), locale))
        .collect();
    let own = Search::of(project, &locales, catalog);
    let others = project.catalogs.iter().filter(|other| *other != catalog);
    let others: Vec<Search<'_>> = others
        .map(|other| Search::of(project, &locales, other))
        .collect();
    let found = files.iter().filter_map(|path| {
        let (place, open) = own.place(path)?;
        let mut others = others.iter().filter_map(|other| other.place(path));
        let taken = others.any(|(_, other)| other < open);
        (!taken).then_some(place)
    });
    found.collect()
}

/// What leads to the files of a catalog.
struct Search<'s> {
    source: &'s Locale,
    /// The project's languages, by their canonical names.
    locales: &'s BTreeMap<Locale, &'s Locale>,
    catalog: &'s CatalogFiles,
    globs: Vec<Glob>,
}

impl<'s> Search<'s> {
    fn of(
        project: &'s Project,
        locales: &'s BTreeMap<Locale, &'s Locale>,
        catalog: &'s CatalogFiles,
    ) -> Self {
        // The translations first: a source's pattern may lead to them too, as
        // `docs/**/*.md` does to `docs/a.nl.md`.
        let patterns = [&catalog.path].into_iter().chain(&catalog.source);
        Self {
            source: &project.source,
            locales,
            catalog,
            globs: patterns.filter_map(|pattern| glob(pattern)).collect(),
        }
    }

    /// The file at `path`, where the catalog leads to it, and how many bytes
    /// of the path it leaves open.
    fn place(&self, path: &str) -> Option<(Place, usize)> {
        // A store names some languages its own way: `nl-NL` is the project's
        // `nl` where the store has no `nl`.
        let listing = (self.catalog.format == FormatId::Fastlane).then(|| Listing::of(path));
        let known = |name: &str| {
            let named = spelled(name)
                .into_iter()
                .chain(listing.iter().flat_map(|listing| listing.locales(name)));
            named
                .map(|locale| locale.canonical())
                .find_map(|locale| self.locales.get(&locale).copied())
        };
        let (glob, found) = self.globs.iter().find_map(|glob| {
            let found = glob.captures_with(path, |slot| known(slot.as_str()).is_some())?;
            Some((glob, found))
        })?;
        let (slots, open): (Vec<_>, Vec<_>) = found
            .iter()
            .partition(|capture| matches!(capture.wildcard(), Wildcard::Slot(_)));
        let named: Vec<&str> = slots.iter().map(Capture::as_str).collect();
        let open: Vec<String> = open.iter().map(|part| part.as_str().to_owned()).collect();
        let left = open.iter().map(String::len).sum();
        let place = Place {
            path: path.to_owned(),
            locale: named
                .first()
                .and_then(|name| known(name))
                .unwrap_or(self.source)
                .clone(),
            pattern: named
                .iter()
                .fold(glob.as_str().to_owned(), |pattern, name| {
                    pattern.replacen(LOCALE, name, 1)
                }),
            open,
            beside: Arc::default(),
        };
        Some((place, left))
    }
}

impl Place {
    /// Where the same texts are in another language, into which the project
    /// is translated. The file need not be there yet. Nothing where the path
    /// of `catalog`, which is this place's, leads to no file with what the
    /// wildcards of this one stand for.
    #[must_use]
    pub fn translated(&self, catalog: &CatalogFiles, locale: &Locale) -> Option<String> {
        let spelled = match catalog.format {
            FormatId::Fastlane => Listing::of(&self.path).spell(locale),
            format => format.spell(locale),
        };
        // The language is written into both, so that their wildcards are the
        // same: the pattern of a source may have no slot for one.
        let from = Glob::new(&self.pattern).ok()?;
        let into = Glob::new(&catalog.path.replace(LOCALE, &spelled)).ok()?;
        into.fill(&from.captures(&self.path)?, &[]).ok()
    }

    /// What the wildcards of its catalog's path stand for, in their order:
    /// `Tax` and `page` for `Modules/Tax/lang/en/page.php` of
    /// `Modules/*/lang/{locale}/*.php`. A translation has those of its source.
    #[must_use]
    pub fn open(&self) -> &[String] {
        &self.open
    }

    /// Keeps that the file at `path`, which is one of those its format reads
    /// with it ([`Format::beside`](crate::Format::beside)), holds `text`.
    ///
    /// Whoever finds a place reads those files before its own is read. What
    /// they held then goes with the place, so a translation that is written
    /// later is still known by the source it was made from.
    pub fn hold(&mut self, path: impl Into<String>, text: impl Into<String>) {
        Arc::make_mut(&mut self.beside).insert(path.into(), text.into());
    }

    /// What the file at `path` holds, where it was [kept](Self::hold).
    #[must_use]
    pub fn held(&self, path: &str) -> Option<&str> {
        self.beside.get(path).map(String::as_str)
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

/// `pattern`, with a slot for the language. Nothing where it is longer than a
/// glob is read.
fn glob(pattern: &str) -> Option<Glob> {
    Glob::with(pattern, Options::new().slots(true)).ok()
}
