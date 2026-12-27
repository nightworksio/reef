//! `[mcp]`: the tools `reef mcp` opens to a coding assistant.

use std::collections::BTreeMap;

use serde::Deserialize;

/// What `reef mcp` lets a coding assistant do: each tool open or closed.
///
/// ```toml
/// [mcp]
/// translate = true
/// add = false
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Mcp {
    /// The tools `reef.toml` opens or closes. [`Mcp::opens`] knows the
    /// others.
    pub set: BTreeMap<McpTool, bool>,
}

impl Mcp {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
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
