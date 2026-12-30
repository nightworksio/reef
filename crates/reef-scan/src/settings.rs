//! What a scan looks for, and where: `[scan]`, with each framework's presets.

use lunarlight_facts::script::Dialect;
use lunarlight_glob::Glob;
use reef_config::{Call, Callee, Config, Framework, Hardcoded, IgnorePreset, Scan};
use reef_model::Locale;

use crate::Pattern;
use crate::shows::Showing;

/// What each framework is known to call with a key, written as `[[scan.call]]`
/// writes it, with the argument that is the key.
const CALLS: &[(Framework, &str, usize)] = &[
    (Framework::Laravel, "__", 0),
    (Framework::Laravel, "trans", 0),
    (Framework::Laravel, "trans_choice", 0),
    (Framework::Laravel, "Lang::get", 0),
    (Framework::Laravel, "Lang::choice", 0),
    (Framework::Laravel, "Lang::has", 0),
    (Framework::Laravel, "Lang::hasForLocale", 0),
    (Framework::Blade, "@lang", 0),
    (Framework::Blade, "@choice", 0),
    (Framework::VueI18n, "$t", 0),
    (Framework::VueI18n, "t", 0),
    (Framework::VueI18n, "$tc", 0),
    (Framework::VueI18n, "tc", 0),
    (Framework::VueI18n, "$te", 0),
    (Framework::VueI18n, "te", 0),
    (Framework::VueI18n, "$tm", 0),
    (Framework::VueI18n, "tm", 0),
    (Framework::VueI18n, "*.$t", 0),
    (Framework::VueI18n, "*.t", 0),
    (Framework::VueI18n, "*.$tc", 0),
    (Framework::VueI18n, "*.tc", 0),
    (Framework::VueI18n, "*.$te", 0),
    (Framework::VueI18n, "*.te", 0),
    (Framework::VueI18n, "*.$tm", 0),
    (Framework::VueI18n, "*.tm", 0),
    (Framework::VueI18n, "<* v-t>", 0),
    (Framework::VueI18n, "<i18n-t keypath>", 0),
    (Framework::VueI18n, "<I18nT keypath>", 0),
    (Framework::VueI18n, "<i18n path>", 0),
    (Framework::I18next, "t", 0),
    (Framework::I18next, "$t", 0),
    (Framework::I18next, "*.t", 0),
    (Framework::I18next, "*.$t", 0),
    (Framework::I18next, "<Trans i18nKey>", 0),
    (Framework::RustI18n, "t!", 0),
    (Framework::RustI18n, "tr!", 0),
    (Framework::Fluent, "fl!", 1),
];

/// The keys a framework looks up itself, which no code of the project names.
const DYNAMIC: &[(Framework, &str)] = &[
    (Framework::Laravel, "auth.failed"),
    (Framework::Laravel, "auth.password"),
    (Framework::Laravel, "auth.throttle"),
    (Framework::Laravel, "pagination.previous"),
    (Framework::Laravel, "pagination.next"),
    (Framework::Laravel, "passwords.reset"),
    (Framework::Laravel, "passwords.sent"),
    (Framework::Laravel, "passwords.throttled"),
    (Framework::Laravel, "passwords.token"),
    (Framework::Laravel, "passwords.user"),
    (Framework::Laravel, "validation.*"),
];

/// The files each preset passes over.
fn ignored(preset: IgnorePreset) -> &'static [&'static str] {
    match preset {
        IgnorePreset::Vendor => &["**/vendor/**"],
        IgnorePreset::NodeModules => &["**/node_modules/**", "**/bower_components/**"],
        IgnorePreset::Build => &[
            "**/dist/**",
            "**/build/**",
            "**/target/**",
            "**/coverage/**",
            "**/public/build/**",
            "**/storage/framework/**",
            "**/bootstrap/cache/**",
            "**/*.min.js",
        ],
        IgnorePreset::Hidden => &["**/.*/**"],
        IgnorePreset::Tests => &[
            "**/tests/**",
            "**/test/**",
            "**/__tests__/**",
            "**/*.test.*",
            "**/*.spec.*",
            "**/*Test.php",
        ],
    }
}

/// The glob of the directories whose every file `glob` matches, where it ends
/// in `/**`, so that a walk need not go into them.
fn directories(glob: &Glob) -> Option<Glob> {
    Glob::new(glob.as_str().strip_suffix("/**")?).ok()
}

/// The language a file is read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// PHP, for Laravel.
    Php,
    /// A Blade template: `.blade.php`.
    Blade,
    /// JavaScript, TypeScript or a component of Vue.
    Script(Dialect),
    /// Rust.
    Rust,
}

impl Language {
    /// The language of the file at `path`, by how its name ends.
    #[must_use]
    pub fn of(path: &str) -> Option<Self> {
        let path = path.to_ascii_lowercase();
        let extension = path.rsplit_once('.').map(|(_, extension)| extension);
        Some(if path.ends_with(".blade.php") {
            Self::Blade
        } else if extension == Some("php") {
            Self::Php
        } else if extension == Some("rs") {
            Self::Rust
        } else {
            match Dialect::of(&path)? {
                Dialect::Declarations => return None,
                dialect => Self::Script(dialect),
            }
        })
    }

    /// The frameworks whose usages are in a file of this language.
    pub(crate) const fn frameworks(self) -> &'static [Framework] {
        match self {
            Self::Php => &[Framework::Laravel],
            Self::Blade => &[Framework::Laravel, Framework::Blade],
            Self::Script(_) => &[Framework::VueI18n, Framework::I18next],
            Self::Rust => &[Framework::RustI18n, Framework::Fluent],
        }
    }
}

/// What a scan looks for, and where.
#[derive(Debug, Clone)]
pub struct Settings {
    frameworks: Vec<Framework>,
    calls: Vec<Call>,
    ignore: Vec<Glob>,
    /// The directories whose every file is ignored.
    directories: Vec<Glob>,
    declared: Vec<Pattern>,
    mentions: bool,
    /// What shows a text, where texts are looked for.
    shows: Option<Showing>,
}

impl Settings {
    /// The settings of a project.
    #[must_use]
    pub fn new(config: &Config) -> Self {
        let settings = Self::of(&config.frameworks, &config.scan);
        if config.looks_for_text() {
            let project = &config.project;
            let languages: Vec<&Locale> = project.locales.iter().chain([&project.source]).collect();
            settings.looking_for(&config.hardcoded, &languages)
        } else {
            settings
        }
    }

    /// The same, looking for the texts the code shows as `hardcoded` says, in a
    /// project in `languages`.
    #[must_use]
    pub fn looking_for(self, hardcoded: &Hardcoded, languages: &[&Locale]) -> Self {
        Self {
            shows: Some(Showing::of(hardcoded, languages)),
            ..self
        }
    }

    /// What shows a text in the file at `path`: none where no text is looked
    /// for there.
    pub(crate) fn shows(&self, path: &str) -> Option<&Showing> {
        self.shows.as_ref().filter(|shows| shows.reads(path))
    }

    /// The settings for code that uses `frameworks`, as `scan` sets them. No
    /// text is looked for but by [`looking_for`](Self::looking_for).
    #[must_use]
    pub fn of(frameworks: &[Framework], scan: &Scan) -> Self {
        let uses = |framework: &Framework| frameworks.contains(framework);
        let preset = CALLS.iter().filter(|(framework, _, _)| uses(framework));
        let preset = preset.filter_map(|(framework, name, key)| {
            Some(Call {
                framework: *framework,
                callee: name.parse::<Callee>().ok()?,
                key: *key,
                values: None,
            })
        });
        let own = scan.calls.iter().filter(|call| uses(&call.framework));
        let presets = scan.ignore_presets.iter().copied().flat_map(ignored);
        // One too long to be read is longer than any path, and matches none.
        let glob = |glob: &str| Glob::new(glob).ok();
        let named = scan.ignore.iter().filter_map(|text| glob(text));
        let presets = presets.filter_map(|text| glob(text));
        let ignore: Vec<Glob> = named.chain(presets).collect();
        let dynamic = DYNAMIC
            .iter()
            .filter(|(framework, _)| scan.dynamic_presets && uses(framework))
            .map(|(_, pattern)| *pattern);
        Self {
            frameworks: frameworks.to_vec(),
            calls: preset.chain(own.cloned()).collect(),
            directories: ignore.iter().filter_map(directories).collect(),
            ignore,
            declared: dynamic
                .chain(scan.dynamic.iter().map(String::as_str))
                .map(Pattern::parse)
                .collect(),
            mentions: scan.mentions,
            shows: None,
        }
    }

    /// The language the file at `path` is read in, or `None` where it is
    /// ignored, or is in no language of a framework the project uses.
    #[must_use]
    pub fn language(&self, path: &str) -> Option<Language> {
        let language = Language::of(path)?;
        let used = language.frameworks().iter().any(|f| self.uses(*f));
        let ignored = self.ignore.iter().any(|glob| glob.matches(path));
        (used && !ignored).then_some(language)
    }

    /// Whether every file under `directory` is ignored, so that a walk need
    /// not go into it. The directory is named from the project's root.
    #[must_use]
    pub fn skips(&self, directory: &str) -> bool {
        self.directories.iter().any(|glob| glob.matches(directory))
    }

    /// The keys that count as used without a usage: those of `[scan]
    /// dynamic`, and what each framework looks up itself.
    #[must_use]
    pub fn declared(&self) -> &[Pattern] {
        &self.declared
    }

    /// Whether a text in code with the shape of a key counts as a use of it.
    #[must_use]
    pub fn mentions(&self) -> bool {
        self.mentions
    }

    /// Whether the project uses `framework`.
    pub(crate) fn uses(&self, framework: Framework) -> bool {
        self.frameworks.contains(&framework)
    }

    /// The frameworks the project uses, in the order it names them.
    pub(crate) fn frameworks(&self) -> &[Framework] {
        &self.frameworks
    }

    /// What takes a key in code of `frameworks`.
    pub(crate) fn calls(&self, frameworks: &[Framework]) -> Vec<&Call> {
        let calls = self.calls.iter();
        calls
            .filter(|call| frameworks.contains(&call.framework))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_call_is_written_as_a_call_is() {
        for (_, name, _) in CALLS {
            let callee: Callee = name.parse().unwrap();
            assert_eq!(callee.to_string(), *name);
        }
    }
}
