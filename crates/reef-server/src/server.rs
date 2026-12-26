//! What the handlers read: the project's settings and the ports a host
//! hands over.

use std::fmt;
use std::sync::Arc;

use lunarlight_clock::Clock;
use lunarlight_files::DynFiles;
use lunarlight_moth::Holds;
use lunarlight_moth_auth::Csrf;
use lunarlight_moth_queue::{DynSender, Queue};
use reef_config::Config;

use crate::hook::Pushed;

/// The path of every file of the project, from its root, as its host lists
/// them: the files port reads and writes a path, and lists none.
pub type Listing = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// What every handler of the API reads.
pub struct Server {
    /// The project's settings.
    pub config: Config,
    /// Its files, where its catalogs and records are.
    pub files: Arc<dyn DynFiles + Send>,
    /// The paths of its files.
    pub listing: Listing,
    /// Now.
    pub clock: Arc<dyn Clock + Send>,
    /// The origins a state-changing request is taken from.
    pub csrf: Csrf,
    /// The queue each push's run is sent to.
    pub pushes: Queue<Pushed>,
    /// What sends to it.
    pub sender: Arc<dyn DynSender + Send>,
    /// Held from an edit's read of the files to its write, so that two
    /// edits at once are made one after the other.
    pub writing: Writing,
}

/// One edit at a time, in one process: what `reef edit` and `reef serve`
/// serve from one checkout. The Worker serves no files truth; the store's
/// compare-and-set is what keeps two edits apart there.
///
/// Tokio's lock, with its `sync` feature alone, which needs no runtime, until
/// Lunarlight's own lands (LUNARLIGHT-ADDITIONS, 2026-12-26): a fair,
/// cancel-safe async mutex, and a lock keyed per project. It is made here
/// alone, and taken in `api::edited`.
#[derive(Debug, Default)]
pub struct Writing(pub(crate) tokio::sync::Mutex<()>);

impl fmt::Debug for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Server")
            .field("pushes", &self.pushes)
            .finish_non_exhaustive()
    }
}

impl Holds<Csrf> for Server {
    fn part(&self) -> Csrf {
        self.csrf.clone()
    }
}
