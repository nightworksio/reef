//! The editor's pages: the files of the app `reef-editor` is built into,
//! which a host hands over, and the page of a host built without them.
//!
//! The app is one page. It is answered at `/` and at each path the app
//! gives a page of its own ([`PATHS`]), so that one opened from a link or
//! read again is that page; every other path is answered as it is without
//! the pages, and one of the API's or the sign-in's that is no route is
//! still none. The files it asks for are under `/assets/`, each named by a
//! hash of its content, so a browser that has one never asks for it again;
//! the page itself is asked for each time, by its version.
//!
//! Nobody is signed in to read them: signing in is one of the pages, and
//! none of them holds anything of the project. Each says what it may run and
//! ask for ([`POLICY`]): nothing of another site's, and nothing written into
//! the page itself.

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;

use http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, ETAG, IF_NONE_MATCH, REFERRER_POLICY,
    X_CONTENT_TYPE_OPTIONS,
};
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use lunarlight_crypto::{Framing, Parts};
use lunarlight_moth::{App, Response};

/// Each path the app has a page of its own at.
pub const PATHS: [&str; 6] = [
    "/",
    "/sign-in",
    "/invite",
    "/invites",
    "/queue/{locale}",
    "/message/{locale}",
];

/// The page every other file is asked for from.
const INDEX: &str = "index.html";

/// What a page may run, ask for and be shown in: its own site's scripts,
/// styles, pictures and requests, and wasm, which is what the app is. No
/// script or style written into the page runs, and no other site shows it in
/// a frame, where a person could be made to click on what they do not see.
pub const POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; \
                          style-src 'self'; img-src 'self'; connect-src 'self'; \
                          form-action 'self'; base-uri 'none'; frame-ancestors 'none'";

/// How long a file named by its content is kept: a year, which is as good as
/// always.
const ALWAYS: &str = "public, max-age=31536000, immutable";

/// That the page is asked for again each time, and sent only where it is
/// another than the browser has.
const ASKED: &str = "no-cache";

/// The page of a host that was built without the editor.
const UNBUILT: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width\">\n<title>Reef</title>\n</head>\n<body>\n\
<h1>Reef</h1>\n\
<p>This <code>reef</code> was built without the editor's pages. Its API answers as it does with \
them.</p>\n\
<p>In a checkout of Reef, run <code>just editor</code> and build <code>reef</code> again.</p>\n\
</body>\n</html>\n";

/// A file as it is answered.
#[derive(Clone)]
struct Kept {
    content: Vec<u8>,
    media: HeaderValue,
    tag: HeaderValue,
}

impl Kept {
    fn of(name: &str, content: &[u8]) -> Self {
        let mut parts = Parts::new(Framing::LittleEndian, "reef/pages/1");
        parts.push(content);
        let tag = format!("\"{}\"", parts.digest().half_hex());
        Self {
            content: content.to_vec(),
            media: HeaderValue::from_static(media(name)),
            // Hex between quotes is what a header's value holds as it is.
            tag: HeaderValue::from_str(&tag).unwrap_or(HeaderValue::from_static("\"\"")),
        }
    }

    /// The answer to a request with the headers `asked`, which keeps it as
    /// `kept` says: with no body where the browser has this very file.
    fn answered(&self, asked: &HeaderMap, kept: &'static str) -> Response {
        let had = asked.get_all(IF_NONE_MATCH).iter();
        let had = had.filter_map(|value| value.to_str().ok());
        let mut had = had.flat_map(|value| value.split(','));
        let same = had.any(|tag| tag.trim().trim_start_matches("W/") == self.tag);
        let mut response = if same {
            let mut response = Response::new(Vec::new());
            *response.status_mut() = StatusCode::NOT_MODIFIED;
            response
        } else {
            let mut response = Response::new(self.content.clone());
            let media = self.media.clone();
            response.headers_mut().insert(CONTENT_TYPE, media);
            response
        };
        let headers = response.headers_mut();
        headers.insert(ETAG, self.tag.clone());
        for (name, value) in said(kept) {
            headers.insert(name, HeaderValue::from_static(value));
        }
        response
    }
}

/// What every page and file says of itself, kept as `kept` says.
const fn said(kept: &'static str) -> [(HeaderName, &'static str); 4] {
    [
        (CACHE_CONTROL, kept),
        (CONTENT_SECURITY_POLICY, POLICY),
        (REFERRER_POLICY, "no-referrer"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ]
}

/// What the file `name` is, by how its name ends: what the editor is built
/// into, and bytes a browser does nothing with for anything else.
fn media(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, kind)| kind) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// The editor's files, as a host has them.
#[derive(Clone)]
pub struct Pages {
    index: Kept,
    assets: BTreeMap<String, Kept>,
}

/// What they are named, and not what they hold.
impl std::fmt::Debug for Pages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pages")
            .field("assets", &self.assets.keys())
            .finish_non_exhaustive()
    }
}

impl Pages {
    /// The pages of `files`, each by its name: `index.html`, and those it
    /// asks for. Without an `index.html` there is no editor, and the page
    /// says how to build one.
    #[must_use]
    pub fn new(files: &[(&str, &[u8])]) -> Self {
        let index = files.iter().find(|(name, _)| *name == INDEX);
        let index = index.map_or(UNBUILT.as_bytes(), |(_, content)| content);
        let assets = files.iter().filter(|(name, _)| *name != INDEX);
        Self {
            index: Kept::of(INDEX, index),
            assets: assets
                .map(|(name, content)| ((*name).to_owned(), Kept::of(name, content)))
                .collect(),
        }
    }

    /// `app`, answering the pages too: to anybody the application answers at
    /// all, signed in or not.
    ///
    /// # Errors
    ///
    /// None the pages meet, unless `app` has a route of theirs already, or a
    /// file has a name no path holds as it is.
    pub fn on<C: Send + Sync + 'static>(self, app: App<C>) -> Result<App<C>, Box<dyn Error>> {
        let mut app = app;
        // A route for each file and each page, and none for anything else: a
        // file there is not is not found, and never the page.
        for (name, file) in self.assets {
            let file = Arc::new(file);
            let asset = move |asked: HeaderMap| std::future::ready(file.answered(&asked, ALWAYS));
            app = app.get(&format!("/assets/{name}"), asset)?;
        }
        let index = Arc::new(self.index);
        for path in PATHS {
            let index = Arc::clone(&index);
            let page = move |asked: HeaderMap| std::future::ready(index.answered(&asked, ASKED));
            app = app.get(path, page)?;
        }
        Ok(app)
    }
}

#[cfg(test)]
mod tests;
