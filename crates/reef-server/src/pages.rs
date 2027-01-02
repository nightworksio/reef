//! The editor's pages: the files of the app `reef-editor` is built into,
//! which a host hands over, and the page of a host built without them.
//!
//! `lunarlight-spa` serves them. The app is one page. It is answered at `/`
//! and at each path the app gives a page of its own ([`PATHS`]), so that one
//! opened from a link or read again is that page; every other path is
//! answered as it is without the pages, and one of the API's or the
//! sign-in's that is no route is still none. The files it asks for are under
//! `/assets/`, each named by a hash of its content, so a browser that has one
//! never asks for it again; the page itself is asked for each time, by its
//! version.
//!
//! Nobody is signed in to read them: signing in is one of the pages, and
//! none of them holds anything of the project. Each says what it may run and
//! ask for ([`held`]): nothing of another site's, and nothing written into
//! the page itself.

use std::error::Error;

use lunarlight_http::csp::{Csp, Directive, Source};
use lunarlight_http::{Referrer, SecurityHeaders};
use lunarlight_moth::App;
use lunarlight_moth_spa::AppSpa as _;
use lunarlight_spa::{Asset, Page, Spa, media_of};

/// Each path the app has a page of its own at.
pub const PATHS: [&str; 8] = [
    "/",
    "/sign-in",
    "/invite",
    "/invites",
    "/keys",
    "/passkeys",
    "/queue/{locale}",
    "/message/{locale}",
];

/// The page every other file is asked for from.
const INDEX: &str = "index.html";

/// What a file is whose name says nothing a browser does anything with.
const BYTES: &str = "application/octet-stream";

/// The page of a host that was built without the editor.
const UNBUILT: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width\">\n<title>Reef</title>\n</head>\n<body>\n\
<h1>Reef</h1>\n\
<p>This <code>reef</code> was built without the editor's pages. Its API answers as it does with \
them.</p>\n\
<p>In a checkout of Reef, run <code>just editor</code> and build <code>reef</code> again.</p>\n\
</body>\n</html>\n";

/// What every page and file says of itself, by the `policy` its page needs:
/// stricter than an app's own, whose page may load anything of its own site.
/// This one loads scripts, styles and pictures and sends requests, and
/// nothing else. No other site shows it in a frame, where a person could be
/// made to click on what they do not see, and none is told its address.
fn held(policy: Csp) -> SecurityHeaders {
    let policy = policy
        .set(Directive::DefaultSrc, [])
        .set(Directive::ImgSrc, [Source::SelfOnly])
        .set(Directive::ConnectSrc, [Source::SelfOnly]);
    SecurityHeaders::strict()
        .csp(policy)
        .referrer(Referrer::NoReferrer)
}

/// `app`, answering the editor's pages too: to anybody the application
/// answers at all, signed in or not. `files` are the editor's, each by its
/// name: `index.html`, and those it asks for. Without an `index.html` there
/// is no editor, and the page says how to build one.
///
/// # Errors
///
/// Where the files are no app a browser could run: the page names one that
/// is not among them, say, or one has a name that holds no hash. And where
/// `app` has a route of theirs already.
pub fn on<C: Send + Sync + 'static>(
    app: App<C>,
    files: &[(&str, &'static [u8])],
) -> Result<App<C>, Box<dyn Error>> {
    let index = files.iter().find(|(name, _)| *name == INDEX);
    let index = index.map_or(UNBUILT.as_bytes(), |(_, content)| *content);
    let assets = files.iter().filter(|(name, _)| *name != INDEX);
    let assets = assets.map(|(name, content)| {
        let media = media_of(name).unwrap_or(BYTES);
        Asset::hashed(format!("/assets/{name}"), media, *content)
    });
    let spa = assets.fold(Spa::new(Page::new(index)), Spa::asset);
    let spa = PATHS.into_iter().fold(spa, Spa::path);
    Ok(app.spa(spa.security_headers(held).site()?)?)
}

#[cfg(test)]
mod tests;
