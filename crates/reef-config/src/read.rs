//! Reading `reef.toml`.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{CatalogFiles, ContextLevel, FormatId, Locale, Project, State, Syntax};
use serde::Deserialize;
use toml::Spanned;
use toml::de::{DeTable, DeValue, Deserializer};

use crate::config::{
    Budget, Check, Checks, Config, Context, Engine, EngineContext, GlossaryUse, Limits, PerLocale,
    PerRequest, Proposer, Provider, Service, Settings,
};
use crate::error::{ConfigError, Errors};
use crate::file::{self, File, Kind, Language, Or, RouteKey, Rule};
use crate::workflow::{Preset, Workflow};

/// The name a person goes by in `[route]`.
const HUMAN: &str = "human";

/// The name the memory goes by in `[route]`, where only the same source
/// counts.
const MEMORY: &str = "tm-exact";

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
        let project = self.project(&file.project, catalogs, file.scan.roots);
        let first = file.engine.first().map(|engine| engine.id.clone());
        let engines = self.engines(file.engine);
        let budget = file.context.budget.as_ref().map(|budget| Budget {
            per_run: budget.tokens,
        });
        let context = self.context(file.context, &engines);
        Config {
            project,
            truth: file.project.truth,
            layer: file.project.layer,
            frameworks: file.scan.frameworks,
            hardcoded: file.scan.hardcoded,
            context,
            budget,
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
        } = written;
        // A String Catalog holds every language.
        if format != FormatId::Xcstrings && !path.contains("{locale}") {
            self.wrong(
                &format!("catalog/{index}/path"),
                "the path does not say where the language is",
                "write `{locale}` there, as in `lang/{locale}/*.php`",
            );
        }
        for (key, path) in [("path", Some(&path)), ("source", source.as_ref())] {
            if path.is_some_and(|path| {
                path.starts_with('/') || path.split('/').any(|part| part == "..")
            }) {
                self.wrong(
                    &format!("catalog/{index}/{key}"),
                    "the path leads out of the project",
                    "write it from the directory `reef.toml` is in",
                );
            }
        }
        CatalogFiles {
            format,
            path,
            source,
            syntax: syntax.unwrap_or(match format {
                FormatId::IcuJson | FormatId::Arb => Syntax::Icu,
                _ => Syntax::Plain,
            }),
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

    fn context(&mut self, written: file::Context, engines: &BTreeMap<String, Engine>) -> Context {
        let levels = written
            .locale
            .into_iter()
            .map(|(language, of)| (language, of.level));
        let limits = Limits {
            preset: written.preset,
            request: self.request("context/request", written.request),
            suggestions: written.suggestions,
            usages: written.usages,
            lines: written.lines,
            neighbours: written.neighbours,
        };
        let mut each = BTreeMap::new();
        for (id, engine) in written.engine {
            let path = format!("context/engine/{id}");
            if !engines.contains_key(&id) {
                self.wrong(
                    &path,
                    format!("there is no engine `{id}`"),
                    "write the id of an `[[engine]]`, or remove it here",
                );
            }
            let limits = Limits {
                preset: engine.preset,
                request: self.request(&format!("{path}/request"), engine.request),
                suggestions: engine.suggestions,
                usages: engine.usages,
                lines: engine.lines,
                neighbours: engine.neighbours,
            };
            let level = engine.level;
            each.insert(id, EngineContext { level, limits });
        }
        Context {
            levels: PerLocale {
                default: written.level.unwrap_or(ContextLevel::Code),
                locales: self.locales("context/locale", levels),
            },
            limits,
            engines: each,
        }
    }

    /// What one request may carry, counted one way, and more than nothing.
    fn request(&mut self, path: &str, written: Option<file::Request>) -> Option<PerRequest> {
        let request = match written? {
            file::Request {
                tokens: Some(tokens),
                chars: None,
            } => PerRequest::Tokens(tokens),
            file::Request {
                tokens: None,
                chars: Some(chars),
            } => PerRequest::Chars(chars),
            file::Request { tokens, .. } => {
                let what = if tokens.is_some() {
                    "`request` is counted in `tokens` and in `chars`"
                } else {
                    "`request` says neither `tokens` nor `chars`"
                };
                self.wrong(
                    path,
                    what,
                    "write `{ tokens = 4000 }` or `{ chars = 2000 }`",
                );
                return None;
            }
        };
        if matches!(request, PerRequest::Tokens(0) | PerRequest::Chars(0)) {
            self.wrong(
                path,
                "a request of nothing carries not even the message",
                "write a number above 0",
            );
        }
        Some(request)
    }

    fn engines(&mut self, written: Vec<file::Engine>) -> BTreeMap<String, Engine> {
        let mut engines = BTreeMap::new();
        for (index, engine) in written.into_iter().enumerate() {
            let path = format!("engine/{index}");
            let id = engine.id.clone();
            if id == HUMAN || id == MEMORY || engines.contains_key(&id) {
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
        let google = engine.kind == Kind::Google;
        let glossaries = engine.kind == Kind::Deepl || google;
        for (key, given, takes, needs) in [
            ("provider", engine.provider.is_some(), llm, llm),
            ("model", engine.model.is_some(), llm, llm),
            ("url", engine.url.is_some(), hosted, hosted),
            ("secret", engine.secret.is_some(), true, !hosted),
            ("max_tokens", engine.max_tokens.is_some(), llm, false),
            ("batch", engine.batch.is_some(), llm, false),
            ("glossary", engine.glossary.is_some(), glossaries, false),
            ("project", engine.project.is_some(), google, google),
            ("location", engine.location.is_some(), google, false),
            (
                "region",
                engine.region.is_some(),
                engine.kind == Kind::Azure,
                false,
            ),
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
        let url = engine.url.clone().unwrap_or_default();
        let service = match engine.kind {
            Kind::Llm => Service::Llm {
                provider: match engine.provider {
                    Some(file::Provider::Openai) => Provider::Openai,
                    Some(file::Provider::Mistral) => Provider::Mistral,
                    Some(file::Provider::OpenaiCompatible) => Provider::OpenaiCompatible { url },
                    // Without a provider there is an error, and no config.
                    Some(file::Provider::Anthropic) | None => Provider::Anthropic,
                },
                model: engine.model.clone().unwrap_or_default(),
            },
            Kind::Deepl => Service::Deepl,
            Kind::Google => Service::Google,
            Kind::Azure => Service::Azure,
            Kind::Libretranslate => Service::Libretranslate { url },
        };
        let settings = self.settings(path, &service, &engine);
        Engine {
            service,
            variable: engine.secret,
            settings,
        }
    }

    /// How the engine `written` is asked, each setting it leaves out as the
    /// preset of `service`.
    fn settings(&mut self, path: &str, service: &Service, written: &file::Engine) -> Settings {
        for (key, value) in [
            ("timeout", written.timeout),
            ("max_tokens", written.max_tokens),
            ("batch", written.batch),
        ] {
            if value == Some(0) {
                self.wrong(
                    &format!("{path}/{key}"),
                    format!("a `{key}` of 0 leaves the engine nothing to do"),
                    "write a number above 0",
                );
            }
        }
        let preset = Settings::preset(service);
        let glossary = match written.glossary.as_deref() {
            None => preset.glossary,
            Some("off") => GlossaryUse::Off,
            Some("sync") if written.kind == Kind::Google => {
                self.wrong(
                    &format!("{path}/glossary"),
                    "Google makes a glossary only from a file in Cloud Storage",
                    "make it there, and write its id, or `off`",
                );
                GlossaryUse::Off
            }
            Some("sync") => GlossaryUse::Sync,
            Some(id) => GlossaryUse::Named(id.to_owned()),
        };
        Settings {
            timeout: written.timeout.unwrap_or(preset.timeout),
            longest: written.max_tokens.unwrap_or(preset.longest),
            batch: written.batch.unwrap_or(preset.batch),
            glossary,
            project: written.project.clone(),
            location: written.location.clone().unwrap_or(preset.location),
            region: written.region.clone(),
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
            let last = names.len().saturating_sub(1);
            for (index, name) in names.iter().enumerate() {
                let at = format!("{path}/{index}");
                if name == MEMORY && index > 0 {
                    self.wrong(
                        &at,
                        "`tm-exact` is asked after an engine, which has been paid by then",
                        "write it first",
                    );
                } else if name == HUMAN && index < last {
                    self.wrong(&at, "nobody is asked after a person", "write `human` last");
                } else if name != HUMAN && name != MEMORY && !engines.contains_key(name) {
                    self.wrong(
                        &at,
                        format!("there is no engine `{name}`"),
                        "write the id of an `[[engine]]`, `human` or `tm-exact`",
                    );
                }
            }
            let chain = names.into_iter().map(|name| match name.as_str() {
                HUMAN => Proposer::Human,
                MEMORY => Proposer::Memory,
                _ => Proposer::Engine(name),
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

/// Whether `name` is written as environment variables are, and keys are not.
fn is_variable(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
        && name
            .chars()
            .all(|character| matches!(character, 'A'..='Z' | '0'..='9' | '_'))
}
