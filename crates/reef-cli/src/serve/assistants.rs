//! The tools of `reef mcp` over HTTP, at `/mcp` beside the editor, where
//! `[mcp]` says `http = true`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lunarlight_http::HostName;
use lunarlight_http::base::host_and_port;
use lunarlight_http::local::Listening;
use lunarlight_moth::{App, Extract, Incoming, Wiring};
use lunarlight_moth_mcp::Mounted as _;
use reef_auth::{Keyed, MCP_PATH, Use};
use reef_config::{McpTool, Truth};
use reef_mcp::{Caller, Engines, Reef};
use reef_server::Server;

use crate::server::{self, Stopped, refused};
use crate::translate::Environment;
use crate::{mcp, walk};

/// Whoever holds the access key of a request.
struct Holder(Keyed);

impl<C> Extract<C> for Holder {
    type Refused = <Keyed as Extract<C>>::Refused;

    fn wiring() -> Wiring {
        <Keyed as Extract<C>>::wiring()
    }

    fn extract(incoming: &Incoming, context: &Arc<C>) -> Result<Self, Self::Refused> {
        Keyed::extract(incoming, context).map(Self)
    }
}

impl From<Holder> for Caller {
    fn from(Holder(keyed): Holder) -> Self {
        let tools = keyed.uses.iter().flat_map(|one| match one {
            Use::Read => &[McpTool::Search, McpTool::Show, McpTool::Check][..],
            Use::Add => &[McpTool::Add],
            Use::Translate => &[McpTool::Translate],
        });
        let tools: BTreeSet<McpTool> = tools.copied().collect();
        Self {
            person: keyed.person,
            tools,
        }
    }
}

/// The project `server` serves from `root`, as the tools work on it, where the
/// editor reads and writes it: written
/// under the same lock as the editor's edits, and asking its engines within the
/// same budget.
pub(super) async fn project(
    root: &Path,
    server: &Server,
    environment: &Environment,
) -> Result<Arc<Reef>, Stopped> {
    let config = server.config.clone();
    let withheld = mcp::withheld(&config, environment)?;
    let engines = if config.mcp.opens(McpTool::Translate) {
        // Which of them cannot be asked was said as the editor's were set up.
        let engines = server::engines(&config, environment).await?;
        Engines::new(engines.built, engines.redactor)
    } else {
        Engines::new(BTreeMap::new(), withheld.clone())
    };
    let engines = engines.counting(Arc::clone(&server.spent));
    let listed = (PathBuf::from(root), config.clone());
    // In `files` truth the store holds no text, only what was said of one.
    let stored = server.store.clone();
    let stored = stored.filter(|_| config.truth != Truth::Files);
    let reef = Reef::new(
        config,
        (
            Arc::clone(&server.files),
            Arc::new(move || walk::files(&listed.0, &listed.1)),
        ),
        Arc::clone(&server.clock),
        withheld,
        engines,
    );
    let reef = stored
        .into_iter()
        .fold(reef, |reef, (kv, space)| reef.over(kv, space));
    let shared = server.writing.shared().into_iter();
    Ok(Arc::new(shared.fold(reef, Reef::writing)))
}

/// `app`, which people reach at `url`, with the tools of `reef`.
pub(super) fn on(app: App<Server>, reef: &Arc<Reef>, url: &str) -> Result<App<Server>, Stopped> {
    let tools = reef_mcp::served::<_, Holder>(reef, listening(url)?).map_err(refused)?;
    app.mcp::<Holder>(MCP_PATH, tools).map_err(refused)
}

/// Where `url`, the origin people reach the editor at, is listened at. A
/// request that names elsewhere is refused.
fn listening(url: &str) -> Result<Listening, Stopped> {
    let (scheme, rest) = url.split_once("://").unwrap_or(("https", url));
    let encrypted = scheme.eq_ignore_ascii_case("https");
    let (host, port) = host_and_port(rest.trim_end_matches('/')).map_err(refused)?;
    let usual = if encrypted { 443 } else { 80 };
    let listening = Listening::here(port.unwrap_or(usual));
    // What is no name is an address, which nobody can have name another.
    let listening = match HostName::new(host) {
        Ok(name) => listening.named(name),
        Err(_) => listening.beyond(),
    };
    Ok(if encrypted {
        listening.encrypted()
    } else {
        listening
    })
}

#[cfg(test)]
mod tests {
    use lunarlight_http::Headers;
    use lunarlight_secret::SecretText;

    use super::*;

    /// Whether a server people reach at `url` answers a request for `host`.
    fn answers(url: &str, host: &str) -> bool {
        let mut headers = Headers::new();
        headers.set("host", SecretText::plain(host));
        listening(url).unwrap().admits_host(&headers).is_ok()
    }

    #[test]
    fn a_request_is_answered_where_people_reach_the_editor_alone() {
        for (url, host) in [
            ("https://translate.example", "translate.example"),
            ("https://translate.example/", "Translate.Example:443"),
            ("https://translate.example:8443", "translate.example:8443"),
            ("http://localhost:4100", "localhost:4100"),
            ("http://localhost", "localhost"),
            ("https://192.0.2.7", "192.0.2.7"),
        ] {
            assert!(answers(url, host), "{url} {host}");
            assert!(!answers(url, "evil.example"), "{url}");
        }
        assert!(!answers(
            "https://translate.example:8443",
            "translate.example"
        ));
        assert!(!answers(
            "https://translate.example",
            "translate.example:80"
        ));
        assert!(listening("https://translate.example:port").is_err());
    }
}
