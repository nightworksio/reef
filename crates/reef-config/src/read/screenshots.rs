//! Reading `[screenshots]`: that each value is one the browser is given.

use super::Reader;
use crate::screenshots::{BROWSERS, MOST_MARGIN, Screenshots};

impl Reader<'_> {
    /// `[screenshots]` as it is `written`, with what is wrong in it named.
    pub(super) fn screenshots(&mut self, written: Screenshots) -> Screenshots {
        if let Some(url) = &written.base_url {
            let host = ["http://", "https://"]
                .iter()
                .find_map(|scheme| url.strip_prefix(scheme));
            if host.is_none_or(|host| host.is_empty() || host.contains(['?', '#', '@'])) {
                self.wrong(
                    "screenshots/base_url",
                    "it is not where an app runs".to_owned(),
                    "write its address alone, as `http://127.0.0.1:8000`",
                );
            }
        }
        for (index, page) in written.pages.iter().enumerate() {
            if !page.starts_with('/') {
                self.wrong(
                    &format!("screenshots/pages/{index}"),
                    format!("`{page}` is no path of the app"),
                    "start it with `/`",
                );
            }
        }
        if !BROWSERS.contains(&written.browser.as_str()) {
            self.wrong(
                "screenshots/browser",
                format!("`{}` is no browser that is driven", written.browser),
                "write `chrome`, `chromium`, `edge` or `firefox`",
            );
        }
        let sides = written.viewport.split_once('x');
        let side = |text: &str| text.parse::<u32>().is_ok_and(|side| side > 0);
        if !sides.is_some_and(|(width, height)| side(width) && side(height)) {
            self.wrong(
                "screenshots/viewport",
                format!("`{}` is no width and height", written.viewport),
                "write both in pixels, as `1280x800`",
            );
        }
        if written.margin > MOST_MARGIN {
            self.wrong(
                "screenshots/margin",
                format!("{} pixels are more than a picture has", written.margin),
                "write 1024 at most",
            );
        }
        written
    }
}
