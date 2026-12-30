//! `reef.toml` as it is written. `read` turns it into a [`Config`](crate::Config).

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

use reef_model::{ContextLevel, FormatId, Locale, Role, State, Syntax};
use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{self, DeserializeOwned, IntoDeserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::Callee;
use crate::SignIn;
use crate::config::{
    Authority, Check, ContextPreset, Framework, Hardcoded, IgnorePreset, Layer, Severity, Truth,
};
use crate::workflow::{Preset, Transition};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct File {
    pub(crate) project: Project,
    #[serde(default)]
    pub(crate) catalog: Vec<Catalog>,
    #[serde(default)]
    pub(crate) scan: Scan,
    #[serde(default)]
    pub(crate) context: Context,
    #[serde(default)]
    pub(crate) engine: Vec<Engine>,
    #[serde(default)]
    pub(crate) route: BTreeMap<RouteKey, Or<Vec<String>>>,
    #[serde(default)]
    pub(crate) workflow: Workflow,
    #[serde(default, rename = "state")]
    pub(crate) record: Record,
    #[serde(default)]
    pub(crate) checks: BTreeMap<Check, Or<Rule>>,
    #[serde(default)]
    pub(crate) glossary: Glossary,
    #[serde(default)]
    pub(crate) editor: Editor,
    #[serde(default)]
    pub(crate) store: crate::Store,
    #[serde(default)]
    pub(crate) publish: crate::Publish,
    #[serde(default)]
    pub(crate) typed: crate::typed::Written,
    #[serde(default)]
    pub(crate) mcp: crate::mcp::WrittenMcp,
    #[serde(default)]
    pub(crate) pseudo: crate::pseudo::Written,
    #[serde(default)]
    pub(crate) screenshots: crate::Screenshots,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Project {
    pub(crate) source: Language,
    #[serde(default)]
    pub(crate) locales: Vec<Language>,
    #[serde(default)]
    pub(crate) truth: Truth,
    #[serde(default)]
    pub(crate) layer: Layer,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Catalog {
    pub(crate) format: FormatId,
    pub(crate) path: String,
    pub(crate) source: Option<String>,
    pub(crate) syntax: Option<Syntax>,
    pub(crate) namespace: Option<String>,
    pub(crate) layout: Option<Layout>,
    pub(crate) front_matter: Option<Vec<String>>,
}

/// Where a document's translations are, when its `path` leads to the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Layout {
    /// In a directory for each language beside the first directories of the
    /// path: `docs/nl/guide/a.md` for `docs/guide/a.md`.
    Directory,
    /// Beside the source, with the language before the extension:
    /// `docs/guide/a.nl.md`.
    Suffix,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Scan {
    pub(crate) roots: Vec<String>,
    pub(crate) frameworks: Vec<Framework>,
    pub(crate) hardcoded: Hardcoded,
    pub(crate) ignore: Vec<String>,
    pub(crate) ignore_presets: Vec<IgnorePreset>,
    pub(crate) dynamic: Vec<String>,
    pub(crate) dynamic_presets: bool,
    pub(crate) call: Vec<Call>,
    pub(crate) mentions: bool,
}

impl Default for Scan {
    fn default() -> Self {
        let preset = crate::Scan::default();
        Self {
            roots: vec![".".to_owned()],
            frameworks: Framework::ALL.to_vec(),
            hardcoded: Hardcoded::default(),
            ignore: preset.ignore,
            ignore_presets: preset.ignore_presets,
            dynamic: preset.dynamic,
            dynamic_presets: preset.dynamic_presets,
            call: Vec::new(),
            mentions: preset.mentions,
        }
    }
}

/// `[context]`. What it shares with `[context.engine.<id>]` is written out in
/// both, because serde refuses unknown fields only where nothing is flattened.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Call {
    pub(crate) framework: Framework,
    pub(crate) name: Callee,
    #[serde(default)]
    pub(crate) key: usize,
    pub(crate) values: Option<usize>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Context {
    pub(crate) level: Option<ContextLevel>,
    pub(crate) budget: Option<Budget>,
    pub(crate) locale: BTreeMap<Language, LocaleContext>,
    pub(crate) engine: BTreeMap<String, EngineContext>,
    pub(crate) preset: Option<ContextPreset>,
    pub(crate) request: Option<Request>,
    pub(crate) suggestions: Option<u32>,
    pub(crate) usages: Option<u32>,
    pub(crate) lines: Option<u32>,
    pub(crate) neighbours: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocaleContext {
    pub(crate) level: ContextLevel,
}

/// `[context.engine.<id>]`.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct EngineContext {
    pub(crate) level: Option<ContextLevel>,
    pub(crate) preset: Option<ContextPreset>,
    pub(crate) request: Option<Request>,
    pub(crate) suggestions: Option<u32>,
    pub(crate) usages: Option<u32>,
    pub(crate) lines: Option<u32>,
    pub(crate) neighbours: Option<u32>,
}

/// What one request may carry: `{ tokens = 4000 }` or `{ chars = 2000 }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    pub(crate) tokens: Option<u32>,
    pub(crate) chars: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Budget {
    pub(crate) tokens: u64,
    /// `run` is the only one there is, and it may be left out.
    #[serde(rename = "per")]
    pub(crate) _per: Option<Per>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Per {
    Run,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Engine {
    pub(crate) id: String,
    pub(crate) kind: Kind,
    pub(crate) provider: Option<Provider>,
    pub(crate) model: Option<String>,
    pub(crate) secret: Option<String>,
    pub(crate) url: Option<String>,
    pub(crate) timeout: Option<u32>,
    pub(crate) max_tokens: Option<u32>,
    pub(crate) batch: Option<u32>,
    pub(crate) glossary: Option<String>,
    pub(crate) project: Option<String>,
    pub(crate) location: Option<String>,
    pub(crate) region: Option<String>,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Kind {
    Llm,
    Deepl,
    Google,
    Azure,
    Libretranslate,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Provider {
    Anthropic,
    Openai,
    Mistral,
    OpenaiCompatible,
}

/// `[workflow]`, and each `[workflow.locale.<tag>]` in it. A locale has no
/// roles or locales of its own, which the reader says.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Workflow {
    pub(crate) preset: Option<Preset>,
    pub(crate) machine: Option<State>,
    pub(crate) source_changed: Option<State>,
    pub(crate) untracked: Option<State>,
    pub(crate) unknown_author: Option<crate::UnknownAuthor>,
    pub(crate) open_to: Option<crate::OpenTo>,
    pub(crate) state: Vec<NamedState>,
    pub(crate) transition: Vec<Transition>,
    pub(crate) role: Vec<NamedRole>,
    pub(crate) ship: BTreeMap<String, Vec<State>>,
    pub(crate) locale: BTreeMap<Language, Workflow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NamedState {
    pub(crate) id: State,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NamedRole {
    pub(crate) id: Role,
    #[serde(default)]
    pub(crate) includes: Vec<Role>,
}

/// `[state]`: where the record of each translation's state is, and who is
/// believed about it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Record {
    pub(crate) dir: String,
    pub(crate) authority: BTreeMap<FormatId, Authority>,
}

impl Default for Record {
    fn default() -> Self {
        let states = crate::States::default();
        Self {
            dir: states.dir,
            authority: states.authority,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Glossary {
    pub(crate) file: String,
}

impl Default for Glossary {
    fn default() -> Self {
        Self {
            file: ".reef/glossary.toml".to_owned(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Editor {
    pub(crate) auth: Vec<SignIn>,
    pub(crate) github: Option<ForgeClient>,
    pub(crate) gitlab: Option<ForgeClient>,
    pub(crate) forgejo: Option<ForgeClient>,
    pub(crate) oidc: Option<OidcClient>,
    pub(crate) people: BTreeMap<String, Member>,
    pub(crate) idle_days: u16,
    pub(crate) session_days: u16,
}

/// `[editor.github]`, `[editor.gitlab]` and `[editor.forgejo]`: the
/// application people sign in to at a forge.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ForgeClient {
    pub(crate) client_id: String,
    pub(crate) url: Option<String>,
    /// Whether the instance at `url` has each address confirmed by a mail.
    #[serde(default)]
    pub(crate) confirms_email: bool,
    pub(crate) name: Option<String>,
}

/// `[editor.oidc]`: the application people sign in to at an `OpenID` provider.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OidcClient {
    pub(crate) issuer: String,
    pub(crate) client_id: String,
    pub(crate) name: Option<String>,
}

/// `[editor.people.<id>]`: one person who may sign in.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Member {
    pub(crate) email: String,
    #[serde(default)]
    pub(crate) roles: Vec<Role>,
    #[serde(default)]
    pub(crate) locales: BTreeMap<Language, Vec<Role>>,
}

impl Default for Editor {
    /// An invite link is the one way that needs no other service.
    fn default() -> Self {
        let session = crate::SessionDays::default();
        Self {
            auth: vec![SignIn::Invite],
            github: None,
            gitlab: None,
            forgejo: None,
            oidc: None,
            people: BTreeMap::new(),
            idle_days: session.idle,
            session_days: session.most,
        }
    }
}

/// A language that exists.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Language(pub(crate) Locale);

/// Read by a visitor, because serde's `try_from` fails after the value was
/// read, when the parser no longer knows which item of a list it was.
impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(LanguageVisitor)
    }
}

struct LanguageVisitor;

impl Visitor<'_> for LanguageVisitor {
    type Value = Language;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a BCP 47 tag, such as `nl` or `pt-BR`")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Language, E> {
        let locale = |text: &str| {
            text.parse::<Locale>()
                .and_then(|locale| locale.validate().map(|()| locale))
        };
        locale(text).map(Language).map_err(|error| {
            let meant = locale(&text.replace('_', "-")).map(|meant| format!("`{meant}`"));
            let expected: &dyn de::Expected = &self;
            E::custom(format!(
                "{error}, expected {}",
                meant.unwrap_or_else(|_| expected.to_string())
            ))
        })
    }
}

/// A key of `[route]`.
#[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(try_from = "String")]
pub(crate) enum RouteKey {
    Default,
    Locale(Language),
}

impl TryFrom<String> for RouteKey {
    type Error = de::value::Error;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text == "default" {
            return Ok(Self::Default);
        }
        Language::deserialize(text.into_deserializer()).map(Self::Locale)
    }
}

/// What one check is set to.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct Rule {
    pub(crate) default: Option<Severity>,
    pub(crate) locale: BTreeMap<Language, Severity>,
    pub(crate) max_ratio: Option<f64>,
    pub(crate) min_source: Option<usize>,
    pub(crate) unsure: Option<Severity>,
}

/// A setting that may be written as one text when that is all it says.
pub(crate) trait Short: DeserializeOwned {
    /// What that text is read as.
    type One: DeserializeOwned;
    /// What it may be written as.
    const EXPECTED: &str;
    fn from_one(one: Self::One) -> Self;
}

impl Short for Rule {
    type One = Severity;
    const EXPECTED: &str = "`off`, `warn`, `error` or a table";

    fn from_one(severity: Severity) -> Self {
        Self {
            default: Some(severity),
            ..Self::default()
        }
    }
}

/// Who translates, in turn.
impl Short for Vec<String> {
    type One = String;
    const EXPECTED: &str = "the id of an engine, or several in a list";

    fn from_one(name: String) -> Self {
        vec![name]
    }
}

/// A [`Short`], written either way. An untagged enum would take both too, but
/// its errors say neither where nor what.
pub(crate) struct Or<T>(pub(crate) T);

impl<'de, T: Short> Deserialize<'de> for Or<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer
            .deserialize_any(OrVisitor(PhantomData))
            .map(Self)
    }
}

struct OrVisitor<T>(PhantomData<T>);

impl<'de, T: Short> Visitor<'de> for OrVisitor<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(T::EXPECTED)
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<T, E> {
        T::One::deserialize(text.into_deserializer()).map(T::from_one)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, list: A) -> Result<T, A::Error> {
        T::deserialize(SeqAccessDeserializer::new(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, table: A) -> Result<T, A::Error> {
        T::deserialize(MapAccessDeserializer::new(table))
    }
}
