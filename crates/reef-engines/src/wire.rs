//! Requests and answers as every engine sends and reads them.

use lunarlight_http::{Http, Method, Request, media};
use lunarlight_secret::SecretText;
use lunarlight_secret::withheld::withheld_text;
use serde_json::Value;

use crate::error::EngineError;

/// The most of what a service said in a refusal that an error repeats.
const SAID: usize = 300;

/// What `answer` says, once it is waited for: a port does nothing before
/// then, as no client sends before then.
pub(crate) async fn awaited<T>(answer: impl FnOnce() -> T) -> T {
    std::future::ready(answer()).await
}

/// A request of `method` to `url` with `body` as JSON, asking for JSON back.
pub(crate) fn json(method: Method, url: &str, body: &Value) -> Request {
    let request = Request::new(method, SecretText::plain(url)).accepting(media::JSON);
    if body.is_null() {
        request
    } else {
        request
            .header("Content-Type", SecretText::plain(media::JSON))
            .body(body.to_string())
    }
}

/// What `http` answers to `request`, read as JSON.
///
/// # Errors
///
/// When nothing answered, when the status is no success, and when what came
/// back is no JSON.
pub(crate) async fn send<C: Http>(http: &C, request: Request) -> Result<Value, EngineError> {
    let response = http
        .send(request)
        .await
        .map_err(|error| EngineError::Unanswered(error.to_string()))?;
    let succeeded = response.succeeded();
    let body = response.body.unwrap_or_default();
    let text = String::from_utf8_lossy(&body);
    if !succeeded {
        let said: String = withheld_text(&text).chars().take(SAID).collect();
        return Err(EngineError::Status {
            status: response.status,
            said,
        });
    }
    serde_json::from_str(&text).map_err(|error| EngineError::Malformed(error.to_string()))
}

/// The text at `path` in `value`, where there is one.
pub(crate) fn text<'v>(value: &'v Value, path: &[&str]) -> Option<&'v str> {
    at(value, path).and_then(Value::as_str)
}

/// The value at `path` in `value`, by keys of objects and indexes of arrays.
pub(crate) fn at<'v>(value: &'v Value, path: &[&str]) -> Option<&'v Value> {
    path.iter()
        .try_fold(value, |value, step| match step.parse::<usize>() {
            Ok(index) => value.get(index),
            Err(_) => value.get(*step),
        })
}

/// The number at `path`, or 0.
pub(crate) fn count(value: &Value, path: &[&str]) -> u64 {
    at(value, path).and_then(Value::as_u64).unwrap_or_default()
}
