//! Reading `reef.toml`.

use std::collections::{BTreeMap, BTreeSet};

use reef_model::{CatalogFiles, ContextLevel, Errors, FormatId, Locale, Mistake, Project, Syntax};
use serde::Deserialize;
use toml::Spanned;
use toml::de::{DeTable, DeValue, Deserializer};

use crate::SignIn;
use crate::config::{
    Authority, Budget, Call, Check, Checks, Config, Context, Engine, EngineContext, Framework,
    GlossaryUse, Hardcoded, Limits, Origin, PerLocale, PerRequest, Proposer, Provider, Scan,
    Service, Settings, Severity, States,
};
use crate::file::{self, File, Kind, Language, Layout, Or, RouteKey, Rule};

mod people;
mod pseudo;
mod screenshots;
mod sign_in;
mod typed;
mod workflow;

/// The name a person goes by in `[route]`.
const HUMAN: &str = "human";

/// The name the memory goes by in `[route]`, where only the same source
/// counts.
const MEMORY: &str = "tm-exact";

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
    let mut config = checked(text).map_err(|found| {
        // A locale's workflow starts from the project's, and finds its
        // mistakes again.
        let mut errors = Vec::with_capacity(found.len());
        for error in found {
            if !errors.contains(&error) {
                errors.push(error);
            }
        }
        Errors::new(file, errors)
    })?;
    file.clone_into(&mut config.origin.file);
    Ok(config)
}

fn checked(text: &str) -> Result<Config, Vec<Mistake>> {
    let written = |error: toml::de::Error| {
        let (what, fix) = explained(error.message());
        let start = error.span().map_or(0, |span| span.start);
        vec![Mistake::at(text, start, what, fix)]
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
    errors: Vec<Mistake>,
}

impl Reader<'_> {
    /// Adds a mistake at `path`: the keys and indexes that lead to it, with
    /// `/` between them. Where a key is absent, the table it belongs in is
    /// the place.
    fn wrong(&mut self, path: &str, what: impl Into<String>, fix: impl Into<String>) {
        let (offset, _) = offset(self.root.get_ref(), path);
        self.errors
            .push(Mistake::at(self.text, offset, what.into(), fix.into()));
    }

    /// `[store]`, its `sync_minutes` a time a Worker's trigger comes round in.
    fn store(&mut self, store: crate::Store) -> crate::Store {
        let most = crate::Store::MOST_SYNC_MINUTES;
        if !(1..=most).contains(&store.syncs_every()) {
            self.wrong(
                "store/sync_minutes",
                "the files and the store cannot be brought together that often".to_owned(),
                format!("write a number of minutes from 1 to {most}, which is a day"),
            );
        }
        store
    }

    /// `[mcp]`, its `similar` a percentage that says something.
    fn mcp(&mut self, written: crate::mcp::WrittenMcp) -> crate::Mcp {
        let similar = written.similar.unwrap_or(crate::Mcp::SIMILAR);
        if !(1..=100).contains(&similar) {
            self.wrong(
                "mcp/similar",
                format!("`{similar}` is no percentage of 1 to 100"),
                "write how alike two texts are, as `similar = 90`; `100` stops a text that is \
                 the same",
            );
        }
        written.read(similar)
    }

    fn config(&mut self, file: File) -> Config {
        let placed = (0..file.catalog.len()).map(|index| {
            let path = format!("catalog/{index}/path");
            position(self.text, offset(self.root.get_ref(), &path).0)
        });
        let origin = Origin {
            file: String::new(),
            catalogs: placed.collect(),
        };
        let catalogs = file.catalog.into_iter().enumerate();
        let catalogs = catalogs
            .map(|(index, catalog)| self.catalog(index, catalog))
            .collect();
        let scan = self.scan(&file.scan);
        let project = self.project(&file.project, catalogs, file.scan.roots);
        let first = file.engine.first().map(|engine| engine.id.clone());
        let engines = self.engines(file.engine);
        let budget = file.context.budget.as_ref().map(|budget| Budget {
            tokens: budget.tokens,
            per: budget.per,
        });
        let context = self.context(file.context, &engines);
        let workflow = self.workflow(file.workflow);
        let session = self.session(file.editor.idle_days, file.editor.session_days);
        let people = self.people(file.editor.people, &file.editor.auth, &workflow);
        let forges = [
            (SignIn::Github, file.editor.github),
            (SignIn::Gitlab, file.editor.gitlab),
            (SignIn::Forgejo, file.editor.forgejo),
        ];
        let providers = self.providers(forges, file.editor.oidc, &file.editor.auth);
        let typed = self.typed(file.typed, &project.catalogs);
        let mcp = self.mcp(file.mcp);
        let pseudo = self.pseudo(file.pseudo, &project);
        let screenshots = self.screenshots(file.screenshots);
        Config {
            project,
            truth: file.project.truth,
            layer: file.project.layer,
            store: self.store(file.store),
            publish: file.publish,
            frameworks: file.scan.frameworks,
            hardcoded: file.scan.hardcoded,
            scan,
            context,
            budget,
            route: self.route(file.route, first, &engines),
            engines,
            workflow,
            states: self.states(file.record),
            checks: self.checks(file.checks),
            glossary: file.glossary.file,
            auth: file.editor.auth,
            providers,
            people,
            session,
            typed,
            mcp,
            pseudo,
            screenshots,
            origin,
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
            if let Some(path) = path {
                self.below(&here(key), path);
            }
        }
        if format == FormatId::Lunarlight && syntax.is_some_and(|syntax| syntax != Syntax::Mf2) {
            self.wrong(
                &here("syntax"),
                "the messages of a Lunarlight crate are MessageFormat 2",
                "remove `syntax`",
            );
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
                FormatId::Lunarlight => Syntax::Mf2,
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

    /// Adds that `written`, at `path`, is not a path in the project, where it
    /// is not.
    fn below(&mut self, path: &str, written: &str) {
        match lunarlight_glob::stays_below(written) {
            Ok(()) => {}
            Err(lunarlight_glob::Error::Backslash) => self.wrong(
                path,
                "the path has a `\\` in it, which not every system reads alike",
                "write `/` between its parts",
            ),
            Err(_) => self.wrong(
                path,
                "the path leads out of the project",
                "write it from the directory `reef.toml` is in",
            ),
        }
    }

    /// `[state]`, where a format may be held to its own states only where
    /// its files write them.
    fn states(&mut self, written: file::Record) -> States {
        if written.dir.is_empty() {
            self.wrong(
                "state/dir",
                "the sidecars have no directory",
                "write one, such as `.reef/state`",
            );
        } else {
            self.below("state/dir", &written.dir);
        }
        for (format, authority) in &written.authority {
            if *authority != Authority::Sidecar && !Authority::keeps_states(*format) {
                let name = format.name();
                self.wrong(
                    &format!("state/authority/{name}"),
                    format!("`{name}` files write no state, so the sidecar holds it"),
                    format!("remove `{name}`, or write `\"sidecar\"`"),
                );
            }
        }
        States {
            dir: written.dir,
            authority: written.authority,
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
            // An id is said in reports and logs, so it holds nothing that
            // could break a line or act on a terminal.
            let named =
                |character: char| character.is_ascii_alphanumeric() || "-_".contains(character);
            if id.is_empty() || !id.chars().all(named) {
                self.wrong(
                    &format!("{path}/id"),
                    format!("`{}` is not an engine id", id.escape_default()),
                    "write one of letters, digits, `-` and `_`, such as `deepl` or `llm-fast`",
                );
            } else if id == HUMAN || id == MEMORY || engines.contains_key(&id) {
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
        } else if let Some(name) = engine.secret.as_deref().filter(|name| is_reserved(name)) {
            // The runner's own, a GitHub token, such as the repository's, or a
            // secret of the server's, which no outside engine is ever sent.
            self.wrong(
                &format!("{path}/secret"),
                format!("`{name}` is kept for GitHub's runner and tokens and `reef serve`, and no engine's key"),
                "keep the engine's key under a name of its own, such as `DEEPL_KEY`",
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
            if call.values == Some(call.key) {
                self.wrong(
                    &format!("scan/call/{index}/values"),
                    "the argument that holds the values is the one that is the key",
                    "write the place of each, from 0, as `key = 0` and `values = 1`",
                );
            }
            Call {
                framework: call.framework,
                callee: call.name.clone(),
                key: call.key,
                values: call.values,
            }
        });
        let calls = calls.collect();
        self.hardcoded(&written.hardcoded);
        Scan {
            calls,
            ignore: written.ignore.clone(),
            ignore_presets: written.ignore_presets.clone(),
            dynamic: written.dynamic.clone(),
            dynamic_presets: written.dynamic_presets,
            mentions: written.mentions,
        }
    }

    /// Adds what is wrong in `[scan] hardcoded`.
    fn hardcoded(&mut self, written: &Hardcoded) {
        for (index, name) in written.attributes.iter().enumerate() {
            let odd = |character: char| character.is_whitespace() || "\"'<>=".contains(character);
            if name.is_empty() || name.starts_with([':', '@']) || name.contains(odd) {
                self.wrong(
                    &format!("scan/hardcoded/attributes/{index}"),
                    format!("`{name}` is no name of an attribute"),
                    "write the name alone, as `data-hint`; one that is bound, as `:data-hint`, \
                     counts by its name too",
                );
            }
        }
        let share = written.min_letter_share;
        if share > 100 {
            self.wrong(
                "scan/hardcoded/min_letter_share",
                format!("`{share}` is no percentage of 0 to 100"),
                "write the least of a text that is letters, as `min_letter_share = 50`",
            );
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

    fn checks(&mut self, written: BTreeMap<Check, Or<Rule>>) -> Checks {
        let mut max_ratio = 1.4;
        // Text under fifty characters often grows by more than half in
        // another language, and says no more.
        let mut min_source = 50;
        let mut unsure = Severity::Warn;
        let mut set = BTreeMap::new();
        for (check, Or(rule)) in written {
            let name = check.name();
            if let Some(least) = rule.min_source {
                if check == Check::Length {
                    min_source = least;
                } else {
                    self.wrong(
                        &format!("checks/{name}/min_source"),
                        format!("`{name}` has no `min_source`"),
                        "set it on `length`",
                    );
                }
            }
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
            let default = rule.default.unwrap_or(check.preset());
            if check == Check::Unknown {
                unsure = rule.unsure.unwrap_or(default.min(unsure));
            } else if rule.unsure.is_some() {
                self.wrong(
                    &format!("checks/{name}/unsure"),
                    format!("`{name}` has no `unsure`"),
                    "set it on `unknown`",
                );
            }
            let severities = PerLocale {
                default,
                locales: self.locales(&format!("checks/{name}/locale"), rule.locale.into_iter()),
            };
            set.insert(check, severities);
        }
        Checks {
            set,
            max_ratio,
            min_source,
            unsure,
        }
    }
}

/// The line and the column, from one, of the setting at `path` in `text`,
/// where it is written. `path` is the keys and indexes that lead to it, with
/// `/` between them.
pub(crate) fn place(text: &str, path: &str) -> Option<(u32, u32)> {
    let root = DeTable::parse(text).ok()?;
    let (offset, whole) = offset(root.get_ref(), path);
    whole.then(|| position(text, offset))
}

/// The line and the column, from one, of the byte `offset` of `text`.
fn position(text: &str, offset: usize) -> (u32, u32) {
    let mistake = Mistake::at(text, offset, "", "");
    (mistake.line, mistake.column)
}

/// The offset in the text of `path` in `root`, and whether every step of it
/// is there. Where one is not, the offset is that of the last step that is,
/// or of the start where none is.
fn offset(root: &DeTable<'_>, path: &str) -> (usize, bool) {
    let mut offset = 0;
    let mut steps = path.split('/');
    let found = steps.next().and_then(|step| entry(root, step));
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
    (offset, value.is_some())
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

/// Whether `name` is one a CI runner sets for itself, or a token of
/// GitHub's: everything GitHub Actions names its own, and the `gh` CLI's
/// `GH_TOKEN` and its kin; or one `reef serve` is run with, whose store, whose
/// links' key and whose mail are no engine's, or that a Postgres server and its
/// clients take a password from. No engine's secret may be one.
#[must_use]
pub fn is_reserved(name: &str) -> bool {
    let kept = [
        "ACTIONS_",
        "GITHUB_",
        "RUNNER_",
        "GH_",
        "REEF_",
        "MAIL_",
        "SMTP_",
        "POSTMARK_",
        "RESEND_",
        "MAILGUN_",
        "POSTGRES_",
    ];
    let named = ["DATABASE_URL", "PGPASSWORD"];
    named.contains(&name) || kept.iter().any(|prefix| name.starts_with(prefix))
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
