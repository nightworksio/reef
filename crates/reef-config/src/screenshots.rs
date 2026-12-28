//! `[screenshots]`: how `reef screenshots` takes a picture of each text in the
//! running app.

use serde::Deserialize;

/// What `reef screenshots` visits, and with what.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Screenshots {
    /// Where the app runs, in the test language: `http://127.0.0.1:8000`.
    pub base_url: Option<String>,
    /// The pages that are visited, each a path of it.
    pub pages: Vec<String>,
    /// A file of what is done first, such as signing in, from the project's
    /// root, as `lunarlight-shots` reads one.
    pub steps: Option<String>,
    /// The browser: `chrome`, `chromium`, `edge` or `firefox`.
    pub browser: String,
    /// The page's width and height in pixels, as `1280x800`.
    pub viewport: String,
    /// How many pixels of the page a picture has around its text.
    pub margin: u32,
    /// Whether an engine is sent the pictures. What a page shows cannot be
    /// redacted, so none is unless this says so: people see them.
    pub send: bool,
}

/// The browsers that are driven.
pub(crate) const BROWSERS: [&str; 4] = ["chrome", "chromium", "edge", "firefox"];

/// The most pixels of the page around a text.
pub(crate) const MOST_MARGIN: u32 = 1024;

impl Default for Screenshots {
    fn default() -> Self {
        Self {
            base_url: None,
            pages: vec!["/".to_owned()],
            steps: None,
            browser: "chrome".to_owned(),
            viewport: "1280x800".to_owned(),
            margin: 48,
            send: false,
        }
    }
}
