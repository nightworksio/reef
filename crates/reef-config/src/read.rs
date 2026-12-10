//! Reading `reef.toml`.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{CatalogFiles, ContextLevel, FormatId, Locale, Project, State, Syntax};
use serde::Deserialize;
use toml::Spanned;
use toml::de::{DeTable, DeValue, Deserializer};

use crate::config::{
    Budget, Call, Check, Checks, Config, Engine, Framework, PerLocale, Proposer, Provider, Scan,
    Service,
};
use crate::error::{ConfigError, Errors};
use crate::file::{self, File, Kind, Language, Layout, Or, RouteKey, Rule};
use crate::workflow::{Preset, Workflow};

/// The name a person goes by in `[route]`.
const HUMAN: &str = "human";

/// The fields of a document's front matter that are translated, unless a
/// catalog names its own: what static sites such as Hugo, Docusaurus and
/// Jekyll show a reader.
const FRONT_MATTER: [&str; 5] = [
    "title",
    "description",
    "summary",
    "sidebar_label",
    "linkTitle",
];

/// The config that `text` holds, read from the file named `file`.
///
/// # Errors
///
/// Every mistake, with its line and the fix. A mistake in how the file is
/// written hides the ones in what it says, so it comes alone.
pub fn read(file: &str, text: &str) -> Result<Config, Errors> {
    checked(text).map_err(|mut errors| {
        errors.sort_by_key(|error| (error.line, error.column));
        Errors {
            file: file.to_owned(),
            errors,
        }
    })
}

fn checked(text: &str) -> Result<Config, Vec<ConfigError>> {
    let written = |error: toml::de::Error| {
        let (what, fix) = explained(error.message());
        let start = error.span().map_or(0, |span| span.start);
        vec![at(text, start, what, fix)]
    };
    let root = DeTable::parse(text).map_err(written)?;
    let file = File::deserialize(Deserializer::from(root.clone())).map_err(written)?;
    let mut reader = Reader {
        text,
        root,
        locales: BTreeSet::new(),
        errors: Vec::new(),
    };
    let config = reader.config(file);
    if reader.errors.is_empty() {
        Ok(config)
    } else {
        Err(reader.errors)
    }
}

/// A mistake at the byte `offset` of `text`.
fn at(text: &str, offset: usize, what: String, fix: String) -> ConfigError {
    let before = text.get(..offset).unwrap_or(text);
    let start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let count = |characters: usize| u32::try_from(characters + 1).unwrap_or(u32::MAX);
    ConfigError {
        line: count(before.matches('\n').count()),
        column: count(
            before.chars().count() - before.get(..start).unwrap_or_default().chars().count(),
        ),
        what,
        fix,
    }
}

/// A parser's message as what is wrong and what to do.
fn explained(message: &str) -> (String, String) {
    if let Some(field) = message.strip_prefix("missing field ") {
        return (format!("{field} is missing"), format!("add {field}"));
    }
    let (what, fix) = message.split_once(", expected ").map_or_else(
        || {
            (
                message,
                "write it as `name = value`, once, with text in quotes".to_owned(),
            )
        },
        |(what, expected)| (what, format!("write {expected}")),
    );
    (what.to_owned(), fix)
}

struct Reader<'t> {
    text: &'t str,
    root: Spanned<DeTable<'t>>,
    /// The project's locales, the source among them.
    locales: BTreeSet<Locale>,
    errors: Vec<ConfigError>,
}

impl Reader<'_> {
    /// Adds a mistake at `path`: the keys and indexes that lead to it, with
    /// `/` between them. Where a key is absent, the table it belongs in is
    /// the place.
    fn wrong(&mut self, path: &str, what: impl Into<String>, fix: impl Into<String>) {
        let mut offset = 0;
        let mut steps = path.split('/');
        let found = steps
            .next()
            .and_then(|step| entry(self.root.get_ref(), step));
        let mut value = found.map(|(start, value)| {
            offset = start;
            value
        });
        for step in steps {
            let next = value.and_then(|value| match value.get_ref() {
                DeValue::Table(table) => entry(table, step),
                DeValue::Array(items) => items
                    .get(step.parse::<usize>().ok()?)
                    .map(|item| (item.span().start, item)),
                _ => None,
            });
            if let Some((start, _)) = next {
                offset = start;
            }
            value = next.map(|(_, value)| value);
        }
        self.errors
            .push(at(self.text, offset, what.into(), fix.into()));
    }

    fn config(&mut self, file: File) -> Config {
        let catalogs = file.catalog.into_iter().enumerate();
        let catalogs = catalogs
            .map(|(index, catalog)| self.catalog(index, catalog))
            .collect();
        let scan = self.scan(&file.scan);
        let project = self.project(&file.project, catalogs, file.scan.roots);
        let first = file.engine.first().map(|engine| engine.id.clone());
        let engines = self.engines(file.engine);
        let levels = file
            .context
            .locale
            .into_iter()
            .map(|(language, of)| (language, of.level));
        Config {
            project,
            truth: file.project.truth,
            layer: file.project.layer,
            frameworks: file.scan.frameworks,
            hardcoded: file.scan.hardcoded,
            scan,
            context: PerLocale {
                default: file.context.level.unwrap_or(ContextLevel::Code),
                locales: self.locales("context/locale", levels),
            },
            budget: file.context.budget.map(|budget| Budget {
                per_run: budget.tokens,
            }),
            route: self.route(file.route, first, &engines),
            engines,
            workflow: self.workflow(file.workflow),
            checks: self.checks(file.checks),
            glossary: file.glossary.file,
            auth: file.editor.auth,
        }
    }

    fn project(
        &mut self,
        written: &file::Project,
        catalogs: Vec<CatalogFiles>,
        roots: Vec<String>,
    ) -> Project {
        let source = written.source.0.clone();
        self.locales.insert(source.clone());
        for (index, Language(locale)) in written.locales.iter().enumerate() {
            if !self.locales.insert(locale.clone()) {
                let what = if *locale == source {
                    format!("`{locale}` is the source, which is not translated")
                } else {
                    format!("`{locale}` is here twice")
                };
                self.wrong(&format!("project/locales/{index}"), what, "remove it");
            }
        }
        Project {
            source,
            locales: written
                .locales
                .iter()
                .map(|language| language.0.clone())
                .collect(),
            catalogs,
            roots,
        }
    }

    fn catalog(&mut self, index: usize, written: file::Catalog) -> CatalogFiles {
        let file::Catalog {
            format,
            path,
            source,
            syntax,
            namespace,
            layout,
            front_matter,
        } = written;
        let here = |key: &str| format!("catalog/{index}/{key}");
        let document = matches!(format, FormatId::Markdown | FormatId::Email);
        let (path, source) = match layout {
            Some(_) if !document => {
                self.wrong(
                    &here("layout"),
                    "only a document has a layout",
                    "remove `layout`, and write `{locale}` in the path",
                );
                (path, source)
            }
            Some(_) if path.contains("{locale}") => {
                self.wrong(
                    &here("layout"),
                    "the path says where the language is already",
                    "remove `layout`, or `{locale}` from the path",
                );
                (path, source)
            }
            Some(layout) => (laid_out(&path, layout), source.or(Some(path))),
            None => (path, source),
        };
        if front_matter.is_some() && format != FormatId::Markdown {
            self.wrong(
                &here("front_matter"),
                "only Markdown has front matter",
                "remove `front_matter`",
            );
        }
        // A String Catalog holds every language.
        if format != FormatId::Xcstrings && !path.contains("{locale}") {
            let fix = if document {
                "write `{locale}` there, or set `layout = \"directory\"` or `\"suffix\"`"
            } else {
                "write `{locale}` there, as in `lang/{locale}/*.php`"
            };
            self.wrong(
                &here("path"),
                "the path does not say where the language is",
                fix,
            );
        }
        for (key, path) in [("path", Some(&path)), ("source", source.as_ref())] {
            if path.is_some_and(|path| {
                path.starts_with('/') || path.split('/').any(|part| part == "..")
            }) {
                self.wrong(
                    &here(key),
                    "the path leads out of the project",
                    "write it from the directory `reef.toml` is in",
                );
            }
        }
        if let Some(namespace) = &namespace {
            self.namespace(index, format, namespace);
        }
        CatalogFiles {
            format,
            path,
            source,
            syntax: syntax.unwrap_or(match format {
                FormatId::IcuJson | FormatId::Arb => Syntax::Icu,
                _ => Syntax::Plain,
            }),
            front_matter: match format {
                FormatId::Markdown => {
                    front_matter.unwrap_or_else(|| FRONT_MATTER.map(str::to_owned).to_vec())
                }
                _ => Vec::new(),
            },
            states: None,
            namespace,
        }
    }

    /// Whether a catalog of `format` can have `namespace` before the keys
    /// code asks for, as Laravel does.
    fn namespace(&mut self, index: usize, format: FormatId, namespace: &str) {
        let at = format!("catalog/{index}/namespace");
        if format != FormatId::LaravelPhp {
            self.wrong(
                &at,
                "only Laravel's PHP files have a namespace",
                "remove it, or set `format = \"laravel-php\"`",
            );
        } else if namespace.is_empty()
            || namespace.contains("::")
            || namespace.contains(char::is_whitespace)
        {
            self.wrong(
                &at,
                format!("`{namespace}` is no namespace"),
                "write the one the service provider gives `loadTranslationsFrom`, as `billing`",
            );
        }
    }

    /// The settings of `table` by locale, each a locale of the project.
    fn locales<T>(
        &mut self,
        path: &str,
        settings: impl Iterator<Item = (Language, T)>,
    ) -> BTreeMap<Locale, T> {
        let settings: BTreeMap<Locale, T> = settings
            .map(|(Language(locale), setting)| (locale, setting))
            .collect();
        for locale in settings.keys() {
            if !self.locales.contains(locale) {
                self.wrong(
                    &format!("{path}/{locale}"),
                    format!("the project has no locale `{locale}`"),
                    "add it to `locales` in `[project]`, or remove it here",
                );
            }
        }
        settings
    }

    fn engines(&mut self, written: Vec<file::Engine>) -> BTreeMap<String, Engine> {
        let mut engines = BTreeMap::new();
        for (index, engine) in written.into_iter().enumerate() {
            let path = format!("engine/{index}");
            let id = engine.id.clone();
            if id == HUMAN || engines.contains_key(&id) {
                self.wrong(
                    &format!("{path}/id"),
                    format!("there is already a `{id}`"),
                    "give this engine another id",
                );
            }
            engines.insert(id, self.engine(&path, engine));
        }
        engines
    }

    fn engine(&mut self, path: &str, engine: file::Engine) -> Engine {
        let llm = engine.kind == Kind::Llm;
        let compatible = engine.provider == Some(file::Provider::OpenaiCompatible);
        let hosted = engine.kind == Kind::Libretranslate || compatible;
        for (key, given, takes, needs) in [
            ("provider", engine.provider.is_some(), llm, llm),
            ("model", engine.model.is_some(), llm, llm),
            ("url", engine.url.is_some(), hosted, hosted),
            ("secret", engine.secret.is_some(), true, !hosted),
        ] {
            if needs && !given {
                self.wrong(
                    path,
                    format!("the engine has no `{key}`"),
                    format!("add `{key}`"),
                );
            } else if given && !takes {
                let fix = format!("remove `{key}`");
                self.wrong(
                    &format!("{path}/{key}"),
                    format!("the engine takes no `{key}`"),
                    fix,
                );
            }
        }
        // What is there may be the key itself, so it is never in the message.
        if engine
            .secret
            .as_deref()
            .is_some_and(|name| !is_variable(name))
        {
            self.wrong(
                &format!("{path}/secret"),
                "`secret` is not the name of an environment variable",
                "write the name the key is kept under, such as `DEEPL_KEY`, and never the key",
            );
        }
        let url = engine.url.unwrap_or_default();
        Engine {
            service: match engine.kind {
                Kind::Llm => Service::Llm {
                    provider: match engine.provider {
                        Some(file::Provider::Openai) => Provider::Openai,
                        Some(file::Provider::Mistral) => Provider::Mistral,
                        Some(file::Provider::OpenaiCompatible) => {
                            Provider::OpenaiCompatible { url }
                        }
                        // Without a provider there is an error, and no config.
                        Some(file::Provider::Anthropic) | None => Provider::Anthropic,
                    },
                    model: engine.model.unwrap_or_default(),
                },
                Kind::Deepl => Service::Deepl,
                Kind::Google => Service::Google,
                Kind::Azure => Service::Azure,
                Kind::Libretranslate => Service::Libretranslate { url },
            },
            variable: engine.secret,
        }
    }

    /// How the code is read. Every pattern holds a part of a key that is
    /// written out, and every call is of a framework the project uses.
    fn scan(&mut self, written: &file::Scan) -> Scan {
        for (index, pattern) in written.dynamic.iter().enumerate() {
            if pattern.chars().all(|character| character == '*') {
                self.wrong(
                    &format!("scan/dynamic/{index}"),
                    "the pattern is no part of a key, so every key would count as used",
                    "write the part that is always there, as in `errors.*`",
                );
            }
        }
        let calls = written.call.iter().enumerate().map(|(index, call)| {
            if !written.frameworks.contains(&call.framework) {
                let name = framework(call.framework);
                self.wrong(
                    &format!("scan/call/{index}/framework"),
                    format!("the project does not use `{name}`"),
                    format!("add `{name}` to `frameworks` in `[scan]`, or remove this call"),
                );
            }
            Call {
                framework: call.framework,
                callee: call.name.clone(),
                key: call.key,
            }
        });
        Scan {
            calls: calls.collect(),
            ignore: written.ignore.clone(),
            ignore_presets: written.ignore_presets.clone(),
            dynamic: written.dynamic.clone(),
            dynamic_presets: written.dynamic_presets,
            mentions: written.mentions,
        }
    }

    fn route(
        &mut self,
        written: BTreeMap<RouteKey, Or<Vec<String>>>,
        first: Option<String>,
        engines: &BTreeMap<String, Engine>,
    ) -> PerLocale<Vec<Proposer>> {
        let mut default = vec![first.map_or(Proposer::Human, Proposer::Engine)];
        let mut locales = Vec::new();
        for (key, Or(names)) in written {
            let path = match &key {
                RouteKey::Default => "route/default".to_owned(),
                RouteKey::Locale(Language(locale)) => format!("route/{locale}"),
            };
            if names.is_empty() {
                self.wrong(
                    &path,
                    "nobody translates here",
                    "write an engine's id, or `human`",
                );
            }
            for (index, name) in names.iter().enumerate() {
                if name != HUMAN && !engines.contains_key(name) {
                    self.wrong(
                        &format!("{path}/{index}"),
                        format!("there is no engine `{name}`"),
                        "write the id of an `[[engine]]`, or `human`",
                    );
                }
            }
            let chain = names.into_iter().map(|name| {
                if name == HUMAN {
                    Proposer::Human
                } else {
                    Proposer::Engine(name)
                }
            });
            match key {
                RouteKey::Default => default = chain.collect(),
                RouteKey::Locale(language) => locales.push((language, chain.collect())),
            }
        }
        PerLocale {
            default,
            locales: self.locales("route", locales.into_iter()),
        }
    }

    /// The preset, with what the project adds to it. A project that names
    /// states and no preset has only its own.
    fn workflow(&mut self, written: file::Workflow) -> Workflow {
        let own = !written.state.is_empty();
        let preset = written.preset.or((!own).then_some(Preset::Standard));
        let mut states = vec![State::new(State::MISSING), State::new(State::OUTDATED)];
        states.extend(preset.map(Preset::states).unwrap_or_default());
        for (index, file::NamedState { id }) in written.state.into_iter().enumerate() {
            if states.contains(&id) {
                self.wrong(
                    &format!("workflow/state/{index}/id"),
                    format!("there is already a state `{id}`"),
                    "remove this one, or give it another id",
                );
            }
            states.push(id);
        }
        let mut transitions = preset.map(Preset::transitions).unwrap_or_default();
        for (index, transition) in written.transition.into_iter().enumerate() {
            for (key, state) in [("from", &transition.from), ("to", &transition.to)] {
                self.state(
                    &format!("workflow/transition/{index}/{key}"),
                    state,
                    &states,
                );
            }
            transitions
                .retain(|other| (&other.from, &other.to) != (&transition.from, &transition.to));
            transitions.push(transition);
        }
        for (environment, shipped) in &written.ship {
            for (index, state) in shipped.iter().enumerate() {
                self.state(
                    &format!("workflow/ship/{environment}/{index}"),
                    state,
                    &states,
                );
            }
        }
        Workflow {
            states,
            transitions,
            ship: written.ship,
        }
    }

    fn state(&mut self, path: &str, state: &State, states: &[State]) {
        if !states.contains(state) {
            let known: Vec<String> = states.iter().map(|state| format!("`{state}`")).collect();
            self.wrong(
                path,
                format!("there is no state `{state}`"),
                format!(
                    "write one of {}, or add a `[[workflow.state]]`",
                    known.join(", ")
                ),
            );
        }
    }

    fn checks(&mut self, written: BTreeMap<Check, Or<Rule>>) -> Checks {
        let mut max_ratio = 1.4;
        let mut set = BTreeMap::new();
        for (check, Or(rule)) in written {
            let name = check.name();
            if let Some(ratio) = rule.max_ratio {
                let path = format!("checks/{name}/max_ratio");
                if check != Check::Length {
                    self.wrong(
                        &path,
                        format!("`{name}` has no `max_ratio`"),
                        "set it on `length`",
                    );
                } else if !(ratio.is_finite() && ratio > 0.0) {
                    self.wrong(
                        &path,
                        "no text is that long",
                        "write a number above 0, such as 1.4",
                    );
                }
                max_ratio = ratio;
            }
            let severities = PerLocale {
                default: rule.default.unwrap_or(check.preset()),
                locales: self.locales(&format!("checks/{name}/locale"), rule.locale.into_iter()),
            };
            set.insert(check, severities);
        }
        Checks { set, max_ratio }
    }
}

/// The value under `key`, with where the key is written.
fn entry<'a, 't>(table: &'a DeTable<'t>, key: &str) -> Option<(usize, &'a Spanned<DeValue<'t>>)> {
    table
        .iter()
        .find(|(written, _)| written.get_ref() == key)
        .map(|(written, value)| (written.span().start, value))
}

/// The name `reef.toml` gives `framework`.
fn framework(framework: Framework) -> String {
    toml::Value::try_from(framework)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Whether `name` is written as environment variables are, and keys are not.
fn is_variable(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
        && name
            .chars()
            .all(|character| matches!(character, 'A'..='Z' | '0'..='9' | '_'))
}

/// Where the translations of the documents `path` leads to are, by `layout`.
///
/// A directory for each language goes after the directories the path names
/// before its first wildcard, so `docs/**/*.md` gives `docs/{locale}/**/*.md`.
/// The language before the extension makes `docs/**/*.{locale}.md`.
fn laid_out(path: &str, layout: Layout) -> String {
    match layout {
        Layout::Directory => {
            let fixed = path
                .match_indices('/')
                .map(|(at, _)| at)
                .take_while(|at| !path.get(..*at).is_some_and(|before| before.contains('*')))
                .last();
            match fixed.map(|at| path.split_at(at)) {
                Some((directories, rest)) => format!("{directories}/{{locale}}{rest}"),
                None => format!("{{locale}}/{path}"),
            }
        }
        Layout::Suffix => match path.rsplit_once('.') {
            Some((name, extension)) if !extension.contains('/') => {
                format!("{name}.{{locale}}.{extension}")
            }
            _ => format!("{path}.{{locale}}"),
        },
    }
}
