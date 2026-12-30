//! The picture of a text where it stands in the running app.
//!
//! | Route | What it answers |
//! | --- | --- |
//! | `GET /api/picture?digest=` | the picture of that digest, a PNG |
//!
//! `reef screenshots` keeps the pictures among the project's files, each named
//! by the digest of its bytes, beside an index of which text has which. What
//! is beside a message says its picture's digest, and a request names no more
//! than that. It is looked for in the index, and no path is made of what the
//! index does not name.

use std::sync::Arc;

use http::HeaderValue;
use http::header::CONTENT_TYPE;
use lunarlight_moth::{Answer as _, Answered, Query};
use lunarlight_problem::Problem;
use reef_engines::project::{Pictures, SCREENS, Unread};

use crate::{Asker, Server, problem};

/// What every picture is answered as, whatever its bytes are.
const PNG: HeaderValue = HeaderValue::from_static("image/png");

/// The picture a request names by its digest, for whoever is admitted.
pub(crate) async fn picture(
    server: Arc<Server>,
    _: Asker,
    query: Query,
) -> Result<Answered, Problem> {
    let digest = query.get("digest").ok().flatten().unwrap_or_default();
    let png = Pictures::png(&server.files, digest).await;
    let png = png.map_err(|what| {
        problem::unread(&Unread {
            path: SCREENS.to_owned(),
            what,
        })
    })?;
    let png = png.ok_or_else(problem::unpictured)?;
    Ok(png.answer().header(CONTENT_TYPE, PNG))
}

#[cfg(test)]
mod tests;
