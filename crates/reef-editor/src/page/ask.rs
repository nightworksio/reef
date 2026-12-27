//! A request sent to the server the page came from.

use leptos::prelude::window;
use reef_editor::api::{Answer, Request, Trouble};
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, RequestInit, Response};

/// What `request` is answered with.
///
/// # Errors
///
/// That nothing answered it.
pub async fn ask(request: &Request) -> Result<Answer, Trouble> {
    sent(request).await.map_err(|_| Trouble::unanswered())
}

async fn sent(request: &Request) -> Result<Answer, JsValue> {
    let init = RequestInit::new();
    init.set_method(request.method);
    if let Some(body) = &request.body {
        let headers = Headers::new()?;
        headers.set("content-type", "application/json")?;
        init.set_headers(&headers);
        init.set_body(&JsValue::from_str(body));
    }
    let answer = window().fetch_with_str_and_init(&request.path, &init);
    let answer: Response = JsFuture::from(answer).await?.dyn_into()?;
    let body = JsFuture::from(answer.text()?).await?;
    Ok(Answer {
        status: answer.status(),
        body: body.as_string().unwrap_or_default(),
    })
}
