//! Translation APIs: `DeepL`, Google Cloud Translation, Azure AI Translator
//! and `LibreTranslate`.
//!
//! Each is sent the texts of a message, one request per message, with its
//! placeholders, tags and syntax kept out of reach as [`crate::protect`]
//! says, and what else its API has a parameter for: `DeepL` the context, the
//! formality and a glossary, Google a glossary, the others nothing. A text
//! is sent for each of the message's conditions the target language uses;
//! a plural category the source has no text for is not made up, so the
//! checks find it missing, and the next engine of a chain repairs it.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::{Mutex, PoisonError};

use lunarlight_egress::{Egress, Resolver};
use lunarlight_http::{Http, Method, Request};
use lunarlight_secret::{Secret, SecretText};
use reef_config::{GlossaryUse, Service, Settings};
use reef_context::render::{self, Mt as Sent};
use reef_context::{Clean, Payload, tokens};
use reef_memory::Formality;
use reef_model::Locale;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::error::EngineError;
use crate::port::{Ask, Engine, Kind};
use crate::proposal::{Proposal, Said};
use crate::protect::{Markup, Protected};
use crate::validate::expected;
use crate::wire;

/// A translation API.
#[derive(Debug)]
pub struct Mt<C> {
    id: String,
    api: Api,
    key: Option<Secret<String>>,
    http: C,
    /// The glossaries `DeepL` keeps, by name, once they were listed.
    glossaries: Mutex<Option<BTreeMap<String, String>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Api {
    Deepl {
        glossary: GlossaryUse,
    },
    Google {
        project: String,
        location: String,
        glossary: Option<String>,
    },
    Azure {
        region: Option<String>,
    },
    Libretranslate {
        url: String,
    },
}

impl<H: Http, R: Resolver> Mt<Egress<H, R>> {
    /// The engine `id` of `service`, asked through `http` with `key`, or
    /// `None` where `service` is a language model.
    #[must_use]
    pub fn new(
        id: &str,
        service: &Service,
        settings: &Settings,
        key: Option<Secret<String>>,
        http: Egress<H, R>,
    ) -> Option<Self> {
        let named = match &settings.glossary {
            GlossaryUse::Named(id) => Some(id.clone()),
            _ => None,
        };
        let api = match service {
            Service::Llm { .. } => return None,
            Service::Deepl => Api::Deepl {
                glossary: settings.glossary.clone(),
            },
            Service::Google => Api::Google {
                project: settings.project.clone().unwrap_or_default(),
                location: settings.location.clone(),
                glossary: named,
            },
            Service::Azure => Api::Azure {
                region: settings.region.clone(),
            },
            Service::Libretranslate { url } => Api::Libretranslate {
                url: url.trim_end_matches('/').to_owned(),
            },
        };
        Some(Self {
            id: id.to_owned(),
            api,
            key,
            http,
            glossaries: Mutex::new(None),
        })
    }
}

impl<C: Http> Engine for Mt<C> {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> Kind {
        Kind::Mt
    }

    fn version(&self) -> String {
        match &self.api {
            Api::Deepl { glossary } => format!("deepl v2 xml; glossary {glossary:?}"),
            Api::Google {
                project,
                location,
                glossary,
            } => format!("google v3 html; {project}/{location}; glossary {glossary:?}"),
            Api::Azure { .. } => "azure 3.0 html".to_owned(),
            Api::Libretranslate { url } => format!("libretranslate html; {url}"),
        }
    }

    async fn propose(&self, asks: &[Ask<'_>]) -> Vec<Result<Proposal, EngineError>> {
        let mut answered = Vec::with_capacity(asks.len());
        for ask in asks {
            answered.push(self.one(ask.payload).await);
        }
        answered
    }
}

impl<C: Http> Mt<C> {
    async fn one(&self, payload: &Payload) -> Result<Proposal, EngineError> {
        let wanted = expected(payload);
        let syntax = payload.message.syntax;
        let texts: Vec<(String, Protected)> = payload
            .message
            .texts
            .iter()
            .map(|text| (text.when.as_ref().map_or("", Clean::as_str), text))
            .filter(|(when, _)| wanted.iter().any(|wanted| wanted == when))
            .map(|(when, text)| (when.to_owned(), Protected::of(text.text.as_str(), syntax)))
            .collect();
        let markup = match self.api {
            Api::Deepl { .. } => Markup::Xml,
            _ => Markup::Html,
        };
        let marked: Vec<String> = texts.iter().map(|(_, text)| text.marked(markup)).collect();
        let sent = render::mt(payload);
        let translated = match &self.api {
            Api::Deepl { glossary } => self.deepl(payload, &sent, glossary, &marked).await?,
            Api::Google {
                project,
                location,
                glossary,
            } => {
                let glossary = glossary
                    .as_ref()
                    .map(|id| format!("projects/{project}/locations/{location}/glossaries/{id}"));
                let url = format!(
                    "https://translation.googleapis.com/v3/projects/{project}/locations/{location}:translateText"
                );
                self.google(payload, &url, glossary, &marked).await?
            }
            Api::Azure { region } => self.azure(payload, region.as_deref(), &marked).await?,
            Api::Libretranslate { url } => self.libretranslate(payload, url, &marked).await?,
        };
        let texts = texts.iter().zip(&translated);
        Ok(Proposal {
            engine: self.id.clone(),
            texts: texts
                .map(|((when, text), translated)| Said::new(when, &text.restored(translated)))
                .collect(),
            confidence: None,
            note: None,
            spent: marked.iter().map(|text| u64::from(tokens(text))).sum(),
        })
    }

    async fn deepl(
        &self,
        payload: &Payload,
        sent: &Sent,
        glossary: &GlossaryUse,
        marked: &[String],
    ) -> Result<Vec<String>, EngineError> {
        let mut body = Map::new();
        body.insert("text".to_owned(), json!(marked));
        body.insert(
            "source_lang".to_owned(),
            json!(language(&payload.from).to_uppercase()),
        );
        body.insert("target_lang".to_owned(), json!(deepl_target(&payload.into)));
        body.insert("tag_handling".to_owned(), json!("xml"));
        body.insert("ignore_tags".to_owned(), json!(["x"]));
        if let Some(context) = &sent.context {
            body.insert("context".to_owned(), json!(context.as_str()));
        }
        if let Some(formality) = sent.formality.and_then(deepl_formality) {
            body.insert("formality".to_owned(), json!(formality));
        }
        if let Some(id) = self.glossary(payload, sent, glossary).await? {
            body.insert("glossary_id".to_owned(), json!(id));
        }
        let request = self.deepl_request(Method::Post, "/v2/translate", &Value::Object(body));
        let reply = wire::send(&self.http, request).await?;
        each(marked.len(), |index| {
            wire::text(&reply, &["translations", &index.to_string(), "text"])
        })
    }

    /// The id of the glossary for `sent`'s terms: the one `reef.toml` names,
    /// or one `DeepL` keeps for exactly these terms, made where it has none.
    async fn glossary(
        &self,
        payload: &Payload,
        sent: &Sent,
        glossary: &GlossaryUse,
    ) -> Result<Option<String>, EngineError> {
        match glossary {
            GlossaryUse::Off => return Ok(None),
            GlossaryUse::Named(id) => return Ok(Some(id.clone())),
            GlossaryUse::Sync => {}
        }
        let entries: Vec<String> = sent
            .glossary
            .iter()
            .map(|(term, translation)| (term.as_str(), translation.as_str()))
            .filter(|(term, translation)| {
                !format!("{term}{translation}").contains(['\t', '\n', '\r'])
            })
            .map(|(term, translation)| format!("{term}\t{translation}"))
            .collect();
        if entries.is_empty() {
            return Ok(None);
        }
        let (from, into) = (language(&payload.from), language(&payload.into));
        let entries = entries.join("\n");
        let digest = Sha256::digest(format!("{from}\n{into}\n{entries}"));
        let name = digest
            .iter()
            .take(8)
            .fold("reef-".to_owned(), |mut name, byte| {
                let _ = write!(name, "{byte:02x}");
                name
            });
        if self.known(&name).is_none() {
            let listed = self.deepl_request(Method::Get, "/v3/glossaries", &Value::Null);
            let listed = wire::send(&self.http, listed).await?;
            let found = wire::at(&listed, &["glossaries"]).and_then(Value::as_array);
            let found = found.into_iter().flatten().filter_map(|glossary| {
                let name = wire::text(glossary, &["name"])?;
                Some((
                    name.to_owned(),
                    wire::text(glossary, &["glossary_id"])?.to_owned(),
                ))
            });
            self.held().get_or_insert_default().extend(found);
        }
        if let Some(id) = self.known(&name) {
            return Ok(Some(id));
        }
        let body = json!({
            "name": name,
            "dictionaries": [{
                "source_lang": from,
                "target_lang": into,
                "entries": entries,
                "entries_format": "tsv",
            }],
        });
        let made = self.deepl_request(Method::Post, "/v3/glossaries", &body);
        let made = wire::send(&self.http, made).await?;
        let id = wire::text(&made, &["glossary_id"])
            .ok_or_else(|| {
                EngineError::Malformed("the glossary that was made has no id".to_owned())
            })?
            .to_owned();
        self.held().get_or_insert_default().insert(name, id.clone());
        Ok(Some(id))
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Option<BTreeMap<String, String>>> {
        self.glossaries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn known(&self, name: &str) -> Option<String> {
        self.held()
            .as_ref()
            .and_then(|known| known.get(name).cloned())
    }

    /// A request to `DeepL`'s `path`, at the host its key is for: a key of
    /// the free API ends in `:fx`.
    fn deepl_request(&self, method: Method, path: &str, body: &Value) -> Request {
        let free = (self.key.as_ref()).is_some_and(|key| key.expose().ends_with(":fx"));
        let host = if free {
            "https://api-free.deepl.com"
        } else {
            "https://api.deepl.com"
        };
        let mut request = wire::json(method, &format!("{host}{path}"), body);
        if let Some(key) = self.key.clone() {
            let auth = SecretText::plain("DeepL-Auth-Key ").then_secret(key);
            request = request.header("Authorization", auth);
        }
        request
    }

    async fn google(
        &self,
        payload: &Payload,
        url: &str,
        glossary: Option<String>,
        marked: &[String],
    ) -> Result<Vec<String>, EngineError> {
        let mut body = json!({
            "contents": marked,
            "mimeType": "text/html",
            "sourceLanguageCode": payload.from.as_str(),
            "targetLanguageCode": payload.into.as_str(),
        });
        let list = if glossary.is_some() {
            "glossaryTranslations"
        } else {
            "translations"
        };
        if let (Some(name), Some(fields)) = (glossary, body.as_object_mut()) {
            fields.insert("glossaryConfig".to_owned(), json!({ "glossary": name }));
        }
        let mut request = wire::json(Method::Post, url, &body);
        if let Some(key) = &self.key {
            request = request.bearer(key.clone());
        }
        let reply = wire::send(&self.http, request).await?;
        each(marked.len(), |index| {
            wire::text(&reply, &[list, &index.to_string(), "translatedText"])
        })
    }

    async fn azure(
        &self,
        payload: &Payload,
        region: Option<&str>,
        marked: &[String],
    ) -> Result<Vec<String>, EngineError> {
        let url = format!(
            "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&from={}&to={}&textType=html",
            payload.from.as_str(),
            payload.into.as_str()
        );
        let body: Vec<Value> = marked.iter().map(|text| json!({ "Text": text })).collect();
        let mut request = wire::json(Method::Post, &url, &Value::Array(body));
        if let Some(key) = &self.key {
            request = request.header("Ocp-Apim-Subscription-Key", SecretText::secret(key.clone()));
        }
        if let Some(region) = region {
            request = request.header("Ocp-Apim-Subscription-Region", SecretText::plain(region));
        }
        let reply = wire::send(&self.http, request).await?;
        each(marked.len(), |index| {
            wire::text(&reply, &[&index.to_string(), "translations", "0", "text"])
        })
    }

    async fn libretranslate(
        &self,
        payload: &Payload,
        url: &str,
        marked: &[String],
    ) -> Result<Vec<String>, EngineError> {
        let mut body = json!({
            "q": marked,
            "source": language(&payload.from),
            "target": language(&payload.into),
            "format": "html",
        });
        let mut request = wire::json(Method::Post, &format!("{url}/translate"), &body);
        if let (Some(key), Some(fields)) = (&self.key, body.as_object_mut()) {
            // The key is in the body, which is then shown by its length alone.
            fields.insert("api_key".to_owned(), json!(key.expose()));
            request = request.sealed_body(body.to_string());
        }
        let reply = wire::send(&self.http, request).await?;
        each(marked.len(), |index| {
            wire::text(&reply, &["translatedText", &index.to_string()])
        })
    }
}

/// The `count` texts `text` finds in an answer, by their index.
fn each<'v>(
    count: usize,
    text: impl Fn(usize) -> Option<&'v str>,
) -> Result<Vec<String>, EngineError> {
    (0..count)
        .map(|index| {
            text(index).map(str::to_owned).ok_or_else(|| {
                EngineError::Malformed(format!("the answer has no text {}", index + 1))
            })
        })
        .collect()
}

/// The language of `locale`, in lower case.
fn language(locale: &Locale) -> String {
    locale.language().unwrap_or_default().to_ascii_lowercase()
}

/// How `DeepL` is told to address the reader: as it prefers, so that a
/// language it cannot do formality in is still translated. Either way is
/// nothing to say.
fn deepl_formality(formality: Formality) -> Option<&'static str> {
    match formality {
        Formality::Any => None,
        Formality::Formal => Some("prefer_more"),
        Formality::Informal => Some("prefer_less"),
    }
}

/// The target language as `DeepL` names it: English and Portuguese by their
/// variety, Chinese by its script.
fn deepl_target(locale: &Locale) -> String {
    let region = locale.region().unwrap_or_default().to_ascii_uppercase();
    let script = locale.script().unwrap_or_default().to_ascii_lowercase();
    match (language(locale).as_str(), region.as_str()) {
        ("en", "GB") => "EN-GB".to_owned(),
        ("en", _) => "EN-US".to_owned(),
        ("pt", "BR") => "PT-BR".to_owned(),
        ("pt", _) => "PT-PT".to_owned(),
        ("zh", "TW" | "HK" | "MO") => "ZH-HANT".to_owned(),
        ("zh", _) if script == "hant" => "ZH-HANT".to_owned(),
        ("zh", _) => "ZH-HANS".to_owned(),
        (other, _) => other.to_ascii_uppercase(),
    }
}

#[cfg(test)]
mod tests;
