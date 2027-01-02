//! What a valid `reef.toml` says, with every default filled in.

use std::collections::BTreeMap;

use lunarlight_doctor::Location;
use reef_model::{ContextLevel, FormatId, Locale, Project, Role};
use serde::{Deserialize, Serialize};

use crate::{Callee, McpTool, SignIn, SignInProvider, Workflow};

/// A project's whole configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// The project, its catalogs and its code.
    pub project: Project,
    /// Where the truth about a translation is.
    pub truth: Truth,
    /// What Reef runs as.
    pub layer: Layer,
    /// What the state is kept in.
    pub store: Store,
    /// How `reef publish` commits.
    pub publish: Publish,
    /// What the code uses to show text.
    pub frameworks: Vec<Framework>,
    /// How text in the code itself is looked for.
    pub hardcoded: Hardcoded,
    /// How the code is read for the keys it uses.
    pub scan: Scan,
    /// How much a translator or an engine is told, and how much one request
    /// may carry.
    pub context: Context,
    /// What a run may cost. Without one, it stops when it is done.
    pub budget: Option<Budget>,
    /// The engines, by their ids.
    pub engines: BTreeMap<String, Engine>,
    /// Who translates, in turn: the first proposes, and each one after it
    /// reviews and repairs.
    pub route: PerLocale<Vec<Proposer>>,
    /// The states a translation goes through, and who moves it, by locale.
    pub workflow: PerLocale<Workflow>,
    /// Where the record of each translation's state is kept, and whether a
    /// catalog's own states or that record are believed.
    pub states: States,
    /// How strict the gate is.
    pub checks: Checks,
    /// The glossary's file.
    pub glossary: String,
    /// How translators sign in to a deployed editor.
    pub auth: Vec<SignIn>,
    /// Who is asked who somebody is, for each way of `auth` that asks a
    /// provider.
    pub providers: BTreeMap<SignIn, SignInProvider>,
    /// What `reef typed` writes.
    pub typed: crate::Typed,
    /// What `reef mcp` opens to a coding assistant.
    pub mcp: crate::Mcp,
    /// The test language `reef pseudo` writes.
    pub pseudo: crate::Pseudo,
    /// How `reef screenshots` takes its pictures.
    pub screenshots: crate::Screenshots,
    /// Who may sign in to it without an invite, by the id each is known by.
    pub people: BTreeMap<String, Member>,
    /// How long whoever signed in stays signed in.
    pub session: SessionDays,
    /// Where it was read, for what is said of it.
    pub origin: Origin,
}

/// Where a config was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    /// Its file, as it was named.
    pub file: String,
    /// The line and the column of the `path` of each `[[catalog]]`, from one.
    pub catalogs: Vec<(u32, u32)>,
}

impl Config {
    /// Where the `path` of the `[[catalog]]` at `index` is written.
    #[must_use]
    pub fn catalog_at(&self, index: usize) -> Location {
        let file = self.origin.file.as_str();
        let place = self.origin.catalogs.get(index);
        place.map_or_else(
            || Location::in_file(file),
            |(line, column)| Location::at_column(file, *line, *column),
        )
    }

    /// The tools an assistant is served over HTTP, in the order they are listed:
    /// those `[mcp]` opens. Where the store alone is the truth `add` is not
    /// one: there the source language is written with the code, and `reef
    /// import` takes what its files do not have out of the store.
    pub fn served_tools(&self) -> impl Iterator<Item = McpTool> {
        let apart = self.truth == Truth::Store;
        let open = self.mcp.open();
        open.filter(move |tool| !apart || *tool != McpTool::Add)
    }

    /// Whether a Worker does something by itself every so many minutes: it keeps
    /// a store that is the truth in step with its branch, and a pull request of
    /// what is edited on the branch.
    #[must_use]
    pub fn is_kept(&self) -> bool {
        self.truth != Truth::Files || self.publish.into == Onto::Pull
    }

    /// Whether text written in the code is looked for: it is not where
    /// `[scan] hardcoded` or `[checks] hardcoded` turns it off.
    #[must_use]
    pub fn looks_for_text(&self) -> bool {
        let severity = self.checks.severity(Check::Hardcoded, &self.project.source);
        self.hardcoded.enabled && severity != Severity::Off
    }
}

/// How long a session of a deployed editor lasts, in days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionDays {
    /// While it is not used.
    pub idle: u16,
    /// From the sign-in, however much it is used.
    pub most: u16,
}

/// A week unused, so that who translates now and then stays signed in, and
/// a month in all. What somebody may do is looked up at each request, so a
/// role taken away does not wait for either.
impl Default for SessionDays {
    fn default() -> Self {
        Self { idle: 7, most: 30 }
    }
}

/// A person who may sign in to a deployed editor, and the roles they hold.
///
/// A person who holds none reads and comments, and changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// The address they sign in by, in lower case: a link is mailed to it, or a
    /// provider says it is theirs.
    pub email: String,
    /// The roles they hold in every language.
    pub roles: Vec<Role>,
    /// The roles they hold in one language besides.
    pub locales: BTreeMap<Locale, Vec<Role>>,
}

impl Member {
    /// What the id of whoever was invited starts with, and the id of nobody
    /// `reef.toml` names.
    pub const INVITED: &str = "invite-";
}

/// A setting that a locale may have its own value of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerLocale<T> {
    /// The value for every other locale.
    pub default: T,
    /// The locales with a value of their own.
    pub locales: BTreeMap<Locale, T>,
}

impl<T> PerLocale<T> {
    /// The value for `locale`, however it is spelled: `iw` has the value
    /// of `he`, as the two are one language.
    #[must_use]
    pub fn get(&self, locale: &Locale) -> &T {
        let canonical = locale.canonical();
        let mut theirs = self.locales.iter();
        let found = theirs.find(|(own, _)| **own == *locale || own.canonical() == canonical);
        found.map_or(&self.default, |(_, value)| value)
    }
}

/// Where the truth about a translation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Truth {
    /// The catalog files in git.
    #[default]
    Files,
    /// The store, which files are exported from.
    Store,
    /// Both, kept in step.
    Hybrid,
}

/// What Reef runs as. Each layer serves everything the one before it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layer {
    /// The binary, on a machine or in GitHub Actions.
    #[default]
    Actions,
    /// Cloudflare Workers.
    Serverless,
    /// The container image.
    Container,
}

/// `[store]`: what the serverless and container layers keep their state in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Store {
    /// The backend. Without one, the layer's preset ([`Store::backend`]).
    pub backend: Option<Backend>,
    /// How many minutes are between two times a Worker brings a store that
    /// holds the truth and the files together, and has what is edited on its
    /// branch in a pull request. Without it,
    /// [`Store::SYNC_MINUTES`].
    pub sync_minutes: Option<u16>,
}

impl Store {
    /// The preset of `sync_minutes`: soon enough that a translator sees what was
    /// pushed while they work, and seldom enough that a forge's limit on
    /// requests is not met.
    pub const SYNC_MINUTES: u16 = 15;

    /// The most it may be: a day.
    pub const MOST_SYNC_MINUTES: u16 = 1_440;

    /// How many minutes are between two times a Worker does that.
    #[must_use]
    pub fn syncs_every(&self) -> u16 {
        self.sync_minutes.unwrap_or(Self::SYNC_MINUTES)
    }

    /// The backend on `layer`: the one written, or the layer's own. That is
    /// no store at all on `actions`, D1 on `serverless` and SQLite on
    /// `container`.
    #[must_use]
    pub fn backend(&self, layer: Layer) -> Backend {
        self.backend.unwrap_or(match layer {
            Layer::Actions => Backend::Files,
            Layer::Serverless => Backend::D1,
            Layer::Container => Backend::Sqlite,
        })
    }
}

/// What keeps the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Backend {
    /// No store: the files in git, and nothing beside them.
    Files,
    /// A SQLite file, on the container's volume.
    Sqlite,
    /// A Postgres server.
    Postgres,
    /// Cloudflare D1.
    D1,
    /// A Cloudflare Durable Object.
    DurableObject,
    /// Workers KV, which cannot compare and set, so `reef doctor` refuses it.
    WorkersKv,
}

/// `[publish]`: how `reef publish` puts what it exports into the repository.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Publish {
    /// Onto a branch with a pull request, or straight onto the base.
    pub into: Onto,
    /// The branch a pull request is made from.
    pub branch: String,
    /// The branch it goes into. Without one, the repository's default.
    pub base: Option<String>,
    /// The commit's message, and the pull request's title.
    pub title: String,
    /// Whom the commit of an edit names as its author, where the editor commits
    /// each.
    pub author: Author,
}

impl Default for Publish {
    /// A pull request, which someone reviews before it lands.
    fn default() -> Self {
        Self {
            into: Onto::Pull,
            branch: "reef/translations".to_owned(),
            base: None,
            title: "Update the translations".to_owned(),
            author: Author::Account,
        }
    }
}

/// Whom the commit of an edit names as its author.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Author {
    /// The account the commit is made with, which says no more than that.
    Account,
    /// Whoever made the edit, by the name and the address `[editor.people]`
    /// gives them, which the repository's history then keeps.
    Person,
}

/// Where `reef publish` commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Onto {
    /// Onto [`Publish::branch`], with a pull request into the base.
    Pull,
    /// Straight onto the base.
    Commit,
}

/// What code uses to show text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Framework {
    /// Laravel's `__()` and its relatives.
    Laravel,
    /// Blade templates.
    Blade,
    /// vue-i18n.
    VueI18n,
    /// i18next.
    I18next,
    /// The `rust-i18n` crate.
    RustI18n,
    /// Fluent, in Rust.
    Fluent,
}

impl Framework {
    /// Every framework.
    pub const ALL: [Self; 6] = [
        Self::Laravel,
        Self::Blade,
        Self::VueI18n,
        Self::I18next,
        Self::RustI18n,
        Self::Fluent,
    ];
}

/// How text in the code itself is looked for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Hardcoded {
    /// Whether it is.
    pub enabled: bool,
    /// The files it is not looked for in, as globs.
    pub ignore: Vec<String>,
    /// Whether the attributes, the calls and the elements Reef knows count
    /// beside those named here, and a file in a directory named for one of the
    /// project's languages is passed over.
    pub presets: bool,
    /// The attributes of an element that show their text to a person, as
    /// `title` does. `helper-text` is `helperText` too.
    pub attributes: Vec<String>,
    /// What shows a text it is called with.
    #[serde(rename = "call")]
    pub calls: Vec<Shows>,
    /// The elements that hold no text to translate, as `code` does.
    pub ignore_elements: Vec<String>,
    /// The fewest letters a text has.
    pub min_letters: u32,
    /// The fewest words a text has.
    pub min_words: u32,
    /// The least of a text's characters that are letters, in percent.
    pub min_letter_share: u8,
    /// Which words count where they stand alone.
    pub lone_words: LoneWords,
    /// Whether a name the project's own translations keep as it is, such as
    /// the app's, is passed over where it stands alone.
    pub learn_names: bool,
}

impl Default for Hardcoded {
    /// Of a text, what `lunarlight-prose` takes for one by itself.
    fn default() -> Self {
        Self {
            enabled: true,
            ignore: Vec::new(),
            presets: true,
            attributes: Vec::new(),
            calls: Vec::new(),
            ignore_elements: Vec::new(),
            min_letters: 2,
            min_words: 1,
            min_letter_share: 50,
            lone_words: LoneWords::Capitalised,
            learn_names: true,
        }
    }
}

/// Which words count as a text where they stand alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LoneWords {
    /// Those written as a label of one word is, `Save`. `or`, `KM` and `A1`
    /// are more often a unit, a value or a code.
    Capitalised,
    /// Every one.
    Any,
}

/// Something code calls with a text it shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shows {
    /// What is called. A class of that name that is made counts as well.
    #[serde(rename = "name")]
    pub callee: Callee,
    /// The argument that is the text, from 0. An attribute's is its value.
    #[serde(default)]
    pub text: usize,
}

/// Where the record of each translation's state is kept, and who is believed
/// about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct States {
    /// The directory of the state sidecars, from the project's root. They
    /// hold the record in `files` mode, and the store does otherwise.
    pub dir: String,
    /// Who holds the state of the translations in a format, for the formats
    /// `reef.toml` sets it for. [`States::authority`] knows the others.
    pub authority: BTreeMap<FormatId, Authority>,
}

impl States {
    /// Who holds the state of the translations in `format`.
    #[must_use]
    pub fn authority(&self, format: FormatId) -> Authority {
        self.authority
            .get(&format)
            .copied()
            .unwrap_or(Authority::preset(format))
    }
}

impl Default for States {
    fn default() -> Self {
        Self {
            dir: ".reef/state".to_owned(),
            authority: BTreeMap::new(),
        }
    }
}

/// Who is believed about where a translation stands, for a format that
/// writes states of its own beside Reef's record of them.
///
/// A format's states are fewer than a workflow's: PO says only whether a
/// message is fuzzy. So the record keeps the finer state for as long as the
/// file says what that state is written as, whoever is believed. They differ
/// only where the file says something else: someone moved the translation
/// in the file, or the record moved without the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Authority {
    /// The file wins. The record follows it, and says so.
    File,
    /// The record wins. The file is put right when the message is next
    /// written, and until then that is said.
    Sidecar,
    /// Neither: it is a conflict, for someone to settle.
    Both,
}

impl Authority {
    /// Who is believed when `reef.toml` does not say: both, for a format
    /// that writes states, and the record for one that writes none.
    ///
    /// A Lunarlight catalog also says which source each translation was made
    /// from, so it knows by itself what is outdated. The file is believed:
    /// were both, each source that is reworded would be a conflict.
    #[must_use]
    pub const fn preset(format: FormatId) -> Self {
        if matches!(format, FormatId::Lunarlight) {
            Self::File
        } else if Self::keeps_states(format) {
            Self::Both
        } else {
            Self::Sidecar
        }
    }

    /// Whether files of `format` write a state for each translation.
    #[must_use]
    pub const fn keeps_states(format: FormatId) -> bool {
        matches!(
            format,
            FormatId::Po | FormatId::Xliff | FormatId::Lunarlight
        )
    }

    /// Its name in `[state.authority]`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Sidecar => "sidecar",
            Self::Both => "both",
        }
    }
}

/// How much a translator or an engine is told, and how much one request may
/// carry. `reef-context` turns it into the plan for one engine and one locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// The level, by locale.
    pub levels: PerLocale<ContextLevel>,
    /// What `[context]` sets for every engine.
    pub limits: Limits,
    /// What `[context.engine.<id>]` sets for one engine, by its id.
    pub engines: BTreeMap<String, EngineContext>,
}

/// What one engine is told.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EngineContext {
    /// The most it is told, whatever a locale asks for.
    pub level: Option<ContextLevel>,
    /// What it sets of the limits. What it leaves out, `[context]` says.
    pub limits: Limits,
}

/// How much context one request carries. Each that is not set comes from
/// the preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits {
    /// The preset the rest comes from.
    pub preset: Option<ContextPreset>,
    /// What one request may carry.
    pub request: Option<PerRequest>,
    /// The most suggestions from the memory.
    pub suggestions: Option<u32>,
    /// The most places in the code.
    pub usages: Option<u32>,
    /// The lines of code shown on each side of a usage.
    pub lines: Option<u32>,
    /// The most other messages shown beside it.
    pub neighbours: Option<u32>,
}

/// How much context a request carries when nothing else is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContextPreset {
    /// Little: what matters most, for a cheap engine or a tight budget.
    Lean,
    /// The preset.
    #[default]
    Standard,
    /// Much: every suggestion, usage and neighbour that helps.
    Rich,
}

/// What one request may carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerRequest {
    /// So many tokens, as a language model counts them.
    Tokens(u32),
    /// So many characters, as a translation API bills them.
    Chars(u32),
}

/// How the code is read for the keys it uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    /// The files that are passed over, as globs from the project's root, beside
    /// those of the presets. `*` is any part of a name and `**` any
    /// directories.
    pub ignore: Vec<String>,
    /// The kinds of files that are passed over without naming them.
    pub ignore_presets: Vec<IgnorePreset>,
    /// The keys code builds when it runs, which count as used. `*` in one is
    /// any text: `errors.*`.
    pub dynamic: Vec<String>,
    /// Whether the keys a framework looks up itself count as used, such as
    /// Laravel's `validation.*`.
    pub dynamic_presets: bool,
    /// What else takes a key, beside what each framework is known to call.
    pub calls: Vec<Call>,
    /// Whether a text in code that has the shape of a key, outside a call
    /// that takes one, counts as a use of it: a key handed to a helper, or
    /// kept in an array, before it is looked up.
    pub mentions: bool,
}

impl Default for Scan {
    fn default() -> Self {
        Self {
            ignore: Vec::new(),
            ignore_presets: IgnorePreset::ALL.to_vec(),
            dynamic: Vec::new(),
            dynamic_presets: true,
            calls: Vec::new(),
            mentions: true,
        }
    }
}

/// A kind of file whose keys are not the app's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IgnorePreset {
    /// What Composer installs: `vendor/`.
    Vendor,
    /// What npm installs: `node_modules/`.
    NodeModules,
    /// What a build writes: `dist/`, `build/`, `target/`, `public/build/`,
    /// compiled views and minified scripts.
    Build,
    /// What is in a directory whose name starts with a dot, such as `.git/`.
    Hidden,
    /// Tests: `tests/`, `__tests__/`, `*.test.*`, `*.spec.*` and `*Test.php`.
    /// A key a test names is not one the app shows.
    Tests,
}

impl IgnorePreset {
    /// Every preset.
    pub const ALL: [Self; 5] = [
        Self::Vendor,
        Self::NodeModules,
        Self::Build,
        Self::Hidden,
        Self::Tests,
    ];
}

/// Something more that code calls with a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The framework whose keys it looks up.
    pub framework: Framework,
    /// What is called.
    pub callee: Callee,
    /// Which argument is the key, from 0. An element's is its attribute.
    pub key: usize,
    /// Which argument holds the values that go into the text, by their names,
    /// from 0. Without one, what it passes is not known.
    pub values: Option<usize>,
}

/// What the engines may cost, in tokens. A run stops cleanly when that is spent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// The most tokens.
    pub tokens: u64,
    /// Over what they are counted.
    pub per: Per,
}

/// What a budget's tokens are counted over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Per {
    /// One run of a command, and a server from its start to its end.
    #[default]
    Run,
    /// A day of UTC, by every process that shares a store.
    Day,
    /// A month of UTC, by the same.
    Month,
}

/// Something that proposes translations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    /// What it asks.
    pub service: Service,
    /// The name its key is read from the environment by. Never the key.
    pub variable: Option<String>,
    /// How it is asked. What `reef.toml` leaves out, the preset of its kind
    /// says.
    pub settings: Settings,
}

/// How an engine is asked, each setting the preset of its kind where
/// `reef.toml` says nothing.
///
/// | Setting | Language model | Translation API |
/// |---|---|---|
/// | `timeout` | 120 seconds | 30 seconds |
/// | `max_tokens` | 4 096 | — |
/// | `batch` | 8 messages | — |
/// | `glossary` | — | `DeepL`: `sync`; Google: none |
/// | `location` | — | Google: `global` |
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// How long one request may take, in seconds.
    pub timeout: u32,
    /// The most tokens a language model may answer with: `max_tokens` in
    /// `reef.toml`.
    pub longest: u32,
    /// The most messages a language model is asked for in one request.
    pub batch: u32,
    /// Which glossary a translation API is given.
    pub glossary: GlossaryUse,
    /// The Google Cloud project, for Google.
    pub project: Option<String>,
    /// The Google Cloud location, for Google.
    pub location: String,
    /// The Azure region of the resource, where it is not global.
    pub region: Option<String>,
}

impl Settings {
    /// The preset for an engine of `service`.
    #[must_use]
    pub fn preset(service: &Service) -> Self {
        let llm = matches!(service, Service::Llm { .. });
        Self {
            timeout: if llm { 120 } else { 30 },
            longest: 4_096,
            batch: 8,
            glossary: match service {
                Service::Deepl => GlossaryUse::Sync,
                _ => GlossaryUse::Off,
            },
            project: None,
            location: "global".to_owned(),
            region: None,
        }
    }
}

/// Which glossary a translation API is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlossaryUse {
    /// None.
    Off,
    /// One Reef makes from the terms of each message and keeps there, named
    /// by what it holds, so the same terms are sent once. `DeepL` only.
    Sync,
    /// The one the service keeps under this id.
    Named(String),
}

/// What an engine asks for a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Service {
    /// A language model.
    Llm {
        /// Who runs it.
        provider: Provider,
        /// Its name.
        model: String,
    },
    /// `DeepL`.
    Deepl,
    /// Google Cloud Translation.
    Google,
    /// Azure AI Translator.
    Azure,
    /// `LibreTranslate`.
    Libretranslate {
        /// Where it runs.
        url: String,
    },
}

impl Service {
    /// Where it runs, where that is `reef.toml`'s to say: none for a service
    /// that is at an address of its own.
    #[must_use]
    pub fn url(&self) -> Option<&str> {
        match self {
            Self::Libretranslate { url }
            | Self::Llm {
                provider: Provider::OpenaiCompatible { url },
                ..
            } => Some(url),
            Self::Llm { .. } | Self::Deepl | Self::Google | Self::Azure => None,
        }
    }
}

/// Who runs a language model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provider {
    /// Anthropic.
    Anthropic,
    /// `OpenAI`.
    Openai,
    /// Mistral.
    Mistral,
    /// Anything with `OpenAI`'s API, such as Ollama.
    OpenaiCompatible {
        /// Where it runs.
        url: String,
    },
}

/// Who proposes a translation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Proposer {
    /// The memory, where it has the same source translated before:
    /// `tm-exact`. It comes first in a route, and nothing after it is asked
    /// when it has one.
    Memory,
    /// A person, through the editor's queue.
    Human,
    /// The engine with this id.
    Engine(String),
}

/// How strict the gate is.
#[derive(Debug, Clone, PartialEq)]
pub struct Checks {
    /// The checks `reef.toml` sets. [`Checks::severity`] knows the others.
    pub set: BTreeMap<Check, PerLocale<Severity>>,
    /// How many times as long as its source a translation may be.
    pub max_ratio: f64,
    /// The fewest characters a source text has for its translation to be
    /// held to `max_ratio`, 50 where `reef.toml` does not say: a short text
    /// may well be twice as long in another language, and say no more.
    pub min_source: usize,
    /// How serious `unknown` is where it is not certain that the key is not
    /// there: a warning unless `reef.toml` says, and never more than `unknown`
    /// itself unless it says so.
    pub unsure: Severity,
}

impl Checks {
    /// What becomes of a translation in `locale` that fails `check`.
    #[must_use]
    pub fn severity(&self, check: Check, locale: &Locale) -> Severity {
        self.set
            .get(&check)
            .map_or_else(|| check.preset(), |set| *set.get(locale))
    }
}

/// A rule of the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Check {
    /// A message is not translated.
    Missing,
    /// No code uses a key.
    Unused,
    /// Code asks for a key that is not there.
    Unknown,
    /// A key is in a translation and not in the source.
    Orphans,
    /// The source has changed since.
    Outdated,
    /// The placeholders are not the source's.
    Placeholders,
    /// The markup is not the source's.
    Markup,
    /// The text breaks its own syntax.
    Syntax,
    /// The plural categories are not the locale's.
    Plurals,
    /// A term is not translated as the glossary says.
    Glossary,
    /// The reader is addressed otherwise than the style guide says.
    Formality,
    /// The text is too long.
    Length,
    /// The code holds text of its own.
    Hardcoded,
}

impl Check {
    /// Its name in `[checks]`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Unused => "unused",
            Self::Unknown => "unknown",
            Self::Orphans => "orphans",
            Self::Outdated => "outdated",
            Self::Placeholders => "placeholders",
            Self::Markup => "markup",
            Self::Syntax => "syntax",
            Self::Plurals => "plurals",
            Self::Glossary => "glossary",
            Self::Formality => "formality",
            Self::Length => "length",
            Self::Hardcoded => "hardcoded",
        }
    }

    /// How serious it is when `reef.toml` does not say: an error for what
    /// would show a user something broken, and a warning for the rest.
    pub(crate) const fn preset(self) -> Severity {
        match self {
            Self::Unknown
            | Self::Placeholders
            | Self::Markup
            | Self::Syntax
            | Self::Plurals
            | Self::Glossary => Severity::Error,
            _ => Severity::Warn,
        }
    }
}

/// What becomes of a failed check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// It is not run.
    Off,
    /// It is reported.
    Warn,
    /// It fails the gate.
    Error,
}
