//! `[mcp]`: the tools Reef opens to a coding assistant, by `reef mcp` and by a
//! deployed editor.

use std::collections::BTreeMap;

use serde::Deserialize;

/// What `reef mcp` lets a coding assistant do: each tool open or closed.
///
/// ```toml
/// [mcp]
/// translate = true
/// add = false
/// similar = 95
/// http = true
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mcp {
    /// The tools `reef.toml` opens or closes. [`Mcp::opens`] knows the
    /// others.
    pub set: BTreeMap<McpTool, bool>,
    /// How alike the source text of a new key and another key's are, in
    /// percent, for `add` to name the other in its place.
    pub similar: u8,
    /// Whether `reef serve` opens them over HTTP too, to whoever holds an
    /// access key somebody made there.
    pub http: bool,
}

/// `[mcp]`, as it is written.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenMcp {
    search: Option<bool>,
    show: Option<bool>,
    check: Option<bool>,
    add: Option<bool>,
    translate: Option<bool>,
    pub(crate) similar: Option<u8>,
    #[serde(default)]
    http: bool,
}

impl WrittenMcp {
    /// The settings, with `similar` as it was read.
    pub(crate) fn read(self, similar: u8) -> Mcp {
        let tools = [
            (McpTool::Search, self.search),
            (McpTool::Show, self.show),
            (McpTool::Check, self.check),
            (McpTool::Add, self.add),
            (McpTool::Translate, self.translate),
        ];
        let set = tools.into_iter();
        Mcp {
            set: set.filter_map(|(tool, open)| Some((tool, open?))).collect(),
            similar,
            http: self.http,
        }
    }
}

impl Default for Mcp {
    fn default() -> Self {
        WrittenMcp::default().read(Self::SIMILAR)
    }
}

impl Mcp {
    /// [`similar`](Self::similar) unless `reef.toml` says: a plural `s` or a
    /// word's ending apart, and no more.
    pub const SIMILAR: u8 = 90;

    /// Whether `tool` is open: as `reef.toml` says, or else its preset. One
    /// that is not is not listed.
    #[must_use]
    pub fn opens(&self, tool: McpTool) -> bool {
        self.set.get(&tool).copied().unwrap_or(tool.preset())
    }

    /// Every tool that is open, in the order they are listed.
    pub fn open(&self) -> impl Iterator<Item = McpTool> {
        McpTool::ALL.into_iter().filter(|tool| self.opens(*tool))
    }
}

/// A tool of `reef mcp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum McpTool {
    /// Finds keys by words in a key, a source text or a translation.
    Search,
    /// One message, with where it stands and where the code uses it.
    Show,
    /// Runs the checks.
    Check,
    /// Adds a key that is not there, with its source text.
    Add,
    /// Has the project's engines translate.
    Translate,
}

impl McpTool {
    /// Every tool, in the order they are listed.
    pub const ALL: [Self; 5] = [
        Self::Search,
        Self::Show,
        Self::Check,
        Self::Add,
        Self::Translate,
    ];

    /// Its name in `[mcp]`, which an assistant calls it by too.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::Show => "show",
            Self::Check => "check",
            Self::Add => "add",
            Self::Translate => "translate",
        }
    }

    /// The tool named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }

    /// Whether it is open when `reef.toml` does not say: every one but
    /// `translate`, whose engines may cost money.
    const fn preset(self) -> bool {
        !matches!(self, Self::Translate)
    }
}
