//! Requests and answers as every engine sends and reads them.

use lunarlight_http::{Http, Method, Request, media};
use lunarlight_secret::withheld::Quoted;
use lunarlight_secret::{REDACTED, Secret, SecretText};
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

/// `said`, which a service said, without `key`: one that repeats the key it
/// was sent has it in no error, whatever the key looks like.
pub(crate) fn without_key(said: &str, key: Option<&Secret<String>>) -> String {
    match key.map(|key| key.expose().as_str()) {
        Some(key) if !key.is_empty() => said.replace(key, REDACTED),
        _ => said.to_owned(),
    }
}

/// Why a request has no answer to read, and whether it cost nothing: it was
/// never sent, or the service turned it away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failed {
    pub(crate) error: EngineError,
    pub(crate) free: bool,
}

/// What is wrong with an answer, which was paid for.
impl From<EngineError> for Failed {
    fn from(error: EngineError) -> Self {
        Self { error, free: false }
    }
}

/// What `http` answers to `request`, which carries `key`, read as JSON.
///
/// # Errors
///
/// When nothing answered, when the status is no success, and when what came
/// back is no JSON.
pub(crate) async fn send<C: Http>(
    http: &C,
    request: Request,
    key: Option<&Secret<String>>,
) -> Result<Value, Failed> {
    let response = http.send(request).await.map_err(|error| Failed {
        error: EngineError::Unanswered(without_key(&error.to_string(), key)),
        free: !error.connected(),
    })?;
    let succeeded = response.succeeded();
    let body = response.body.unwrap_or_default();
    let text = String::from_utf8_lossy(&body);
    if !succeeded {
        let said = Quoted::excerpt(&without_key(&text, key), SAID);
        return Err(Failed {
            error: EngineError::Status {
                status: response.status,
                said: said.to_string(),
            },
            free: true,
        });
    }
    let read = serde_json::from_str(&text);
    Ok(read.map_err(|error| EngineError::Malformed(error.to_string()))?)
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

#[cfg(test)]
mod tests;
