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
use std::sync::{Mutex, PoisonError};

use lunarlight_crypto::Digest;
use lunarlight_egress::{Egress, Resolver};
use lunarlight_http::{Base, Credential, Http, Method, Plain, Request};
use lunarlight_secret::{Secret, SecretText};
use reef_config::{GlossaryUse, Service, Settings};
use reef_context::{Clean, Payload, render, tokens};
use reef_memory::Formality;
use reef_model::Locale;
use serde_json::{Map, Value, json};

use crate::build::Unbuilt;
use crate::error::EngineError;
use crate::port::{Ask, Engine, Kind, Proposed};
use crate::proposal::{Proposal, Said};
use crate::protect::{Markup, Protected};
use crate::validate::expected;
use crate::wire::{self, Failed};

/// A translation API.
#[derive(Debug)]
pub struct Mt<C> {
    id: String,
    api: Api,
    key: Option<Credential>,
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
    /// The engine `id` of `service`, asked through `http` with `key`.
    ///
    /// # Errors
    ///
    /// Where `service` is a language model, and where its `url` is not one a
    /// key may be sent to: no URL of a host, or one with a login in it, which
    /// the error leaves out. Where the key is not one a header carries as it
    /// is, such as one with the line end of the file it was read from.
    pub fn new(
        id: &str,
        service: &Service,
        settings: &Settings,
        key: Option<Secret<String>>,
        http: Egress<H, R>,
    ) -> Result<Self, Unbuilt> {
        let failed = |why: String| Unbuilt {
            engine: id.to_owned(),
            why,
        };
        let named = match &settings.glossary {
            GlossaryUse::Named(id) => Some(id.clone()),
            _ => None,
        };
        let api = match service {
            Service::Llm { .. } => {
                return Err(failed("a language model is no translation API".to_owned()));
            }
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
            Service::Libretranslate { url } => {
                let base = Base::new(url, Plain::Allowed)
                    .map_err(|error| failed(format!("its `url`: {error}")))?;
                Api::Libretranslate {
                    url: base.as_str().trim_end_matches('/').to_owned(),
                }
            }
        };
        let key = key.map(Credential::new).transpose();
        Ok(Self {
            id: id.to_owned(),
            api,
            key: key.map_err(|error| failed(format!("its key: {error}")))?,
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

    async fn propose(&self, asks: &[Ask<'_>]) -> Proposed {
        let terms = terms(asks);
        let mut proposed = Proposed {
            answers: Vec::with_capacity(asks.len()),
            spent: 0,
        };
        for ask in asks {
            let (answer, spent) = self.one(ask.payload, &terms).await;
            proposed.answers.push(answer);
            proposed.spent += spent;
        }
        proposed
    }
}

/// The glossary's terms for a pair of languages, and how each is translated.
type Terms = BTreeMap<(String, String), BTreeMap<String, String>>;

/// The terms of all of `asks`, by their languages: one glossary serves every
/// message of a call, rather than one for each set of terms a message has.
fn terms(asks: &[Ask<'_>]) -> Terms {
    let mut terms = Terms::new();
    for ask in asks {
        for (term, translation) in &render::mt(ask.payload).glossary {
            let (term, translation) = (term.as_str(), translation.as_str());
            // A glossary is lines of two columns, which neither can hold.
            if !format!("{term}{translation}").contains(['\t', '\n', '\r']) {
                let of_pair = terms.entry(pair(ask.payload)).or_default();
                of_pair
                    .entry(term.to_owned())
                    .or_insert_with(|| translation.to_owned());
            }
        }
    }
    terms
}

/// The languages `payload` is translated between.
fn pair(payload: &Payload) -> (String, String) {
    (language(&payload.from), language(&payload.into))
}

impl<C: Http> Mt<C> {
    /// What is proposed for `payload`, and what asking cost. A request that
    /// was not sent, or that the service turned away, costs nothing.
    async fn one(&self, payload: &Payload, terms: &Terms) -> (Result<Proposal, EngineError>, u64) {
        let wanted = expected(payload);
        let (syntax, writes) = (payload.message.syntax, payload.message.writes);
        let texts: Vec<(String, Protected)> = payload
            .message
            .texts
            .iter()
            .map(|text| (text.when.as_ref().map_or("", Clean::as_str), text))
            .filter(|(when, _)| wanted.iter().any(|wanted| wanted == when))
            .map(|(when, text)| {
                let text = Protected::of(text.text.as_str(), syntax, writes);
                (when.to_owned(), text)
            })
            .collect();
        let markup = match self.api {
            Api::Deepl { .. } => Markup::Xml,
            _ => Markup::Html,
        };
        let marked: Result<Vec<String>, _> =
            texts.iter().map(|(_, text)| text.marked(markup)).collect();
        let marked = match marked {
            Ok(marked) => marked,
            Err(error) => return (Err(EngineError::Unsendable(error.to_string())), 0),
        };
        let cost = marked.iter().map(|text| u64::from(tokens(text))).sum();
        let translated = match self.translated(payload, terms, &marked).await {
            Ok(translated) => translated,
            Err(failed) => return (Err(failed.error), if failed.free { 0 } else { cost }),
        };
        let texts = texts.iter().zip(&translated);
        let proposal = Proposal {
            engine: self.id.clone(),
            texts: texts
                .map(|((when, text), translated)| Said::new(when, &text.restored(translated)))
                .collect(),
            confidence: None,
            note: None,
        };
        (Ok(proposal), cost)
    }

    /// What the service answers for each text of `marked`.
    async fn translated(
        &self,
        payload: &Payload,
        terms: &Terms,
        marked: &[String],
    ) -> Result<Vec<String>, Failed> {
        match &self.api {
            Api::Deepl { glossary } => {
                let glossary = self.glossary(payload, terms, glossary).await?;
                self.deepl(payload, glossary, marked).await
            }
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
                self.google(payload, &url, glossary, marked).await
            }
            Api::Azure { region } => self.azure(payload, region.as_deref(), marked).await,
            Api::Libretranslate { url } => self.libretranslate(payload, url, marked).await,
        }
    }

    async fn deepl(
        &self,
        payload: &Payload,
        glossary: Option<String>,
        marked: &[String],
    ) -> Result<Vec<String>, Failed> {
        let sent = render::mt(payload);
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
        if let Some(id) = glossary {
            body.insert("glossary_id".to_owned(), json!(id));
        }
        let request = self.deepl_request(Method::Post, "/v2/translate", &Value::Object(body));
        let reply = self.send(request).await?;
        each(marked.len(), |index| {
            wire::text(&reply, &["translations", &index.to_string(), "text"])
        })
    }

    /// The id of the glossary for `payload`: the one `reef.toml` names, or one
    /// `DeepL` keeps for exactly the `terms` of its languages, made where it
    /// has none.
    async fn glossary(
        &self,
        payload: &Payload,
        terms: &Terms,
        glossary: &GlossaryUse,
    ) -> Result<Option<String>, Failed> {
        match glossary {
            GlossaryUse::Off => return Ok(None),
            GlossaryUse::Named(id) => return Ok(Some(id.clone())),
            GlossaryUse::Sync => {}
        }
        let pair = pair(payload);
        let Some(of_pair) = terms.get(&pair) else {
            return Ok(None);
        };
        let (from, into) = pair;
        let entries: Vec<String> = of_pair
            .iter()
            .map(|(term, translation)| format!("{term}\t{translation}"))
            .collect();
        let entries = entries.join("\n");
        let digest = Digest::of(format!("{from}\n{into}\n{entries}"));
        let name: String = "reef-"
            .chars()
            .chain(digest.hex().chars().take(16))
            .collect();
        if self.known(&name).is_none() {
            let listed = self.deepl_request(Method::Get, "/v3/glossaries", &Value::Null);
            let listed = self.send(listed).await?;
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
        let made = self.send(made).await?;
        let id = wire::text(&made, &["glossary_id"])
            .ok_or_else(|| {
                EngineError::Malformed("the glossary that was made has no id".to_owned())
            })?
            .to_owned();
        self.held().get_or_insert_default().insert(name, id.clone());
        Ok(Some(id))
    }

    async fn send(&self, request: Request) -> Result<Value, Failed> {
        wire::send(
            &self.http,
            request,
            self.key.as_ref().map(Credential::secret),
        )
        .await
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
        let free = (self.key.as_ref()).is_some_and(|key| key.secret().expose().ends_with(":fx"));
        let host = if free {
            "https://api-free.deepl.com"
        } else {
            "https://api.deepl.com"
        };
        let mut request = wire::json(method, &format!("{host}{path}"), body);
        if let Some(key) = &self.key {
            request = request.header("Authorization", key.under("DeepL-Auth-Key"));
        }
        request
    }

    async fn google(
        &self,
        payload: &Payload,
        url: &str,
        glossary: Option<String>,
        marked: &[String],
    ) -> Result<Vec<String>, Failed> {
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
            request = request.bearer(key);
        }
        let reply = self.send(request).await?;
        each(marked.len(), |index| {
            wire::text(&reply, &[list, &index.to_string(), "translatedText"])
        })
    }

    async fn azure(
        &self,
        payload: &Payload,
        region: Option<&str>,
        marked: &[String],
    ) -> Result<Vec<String>, Failed> {
        let url = format!(
            "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&from={}&to={}&textType=html",
            payload.from.as_str(),
            payload.into.as_str()
        );
        let body: Vec<Value> = marked.iter().map(|text| json!({ "Text": text })).collect();
        let mut request = wire::json(Method::Post, &url, &Value::Array(body));
        if let Some(key) = &self.key {
            request = request.header("Ocp-Apim-Subscription-Key", key.value());
        }
        if let Some(region) = region {
            request = request.header("Ocp-Apim-Subscription-Region", SecretText::plain(region));
        }
        let reply = self.send(request).await?;
        each(marked.len(), |index| {
            wire::text(&reply, &[&index.to_string(), "translations", "0", "text"])
        })
    }

    async fn libretranslate(
        &self,
        payload: &Payload,
        url: &str,
        marked: &[String],
    ) -> Result<Vec<String>, Failed> {
        let mut body = json!({
            "q": marked,
            "source": language(&payload.from),
            "target": language(&payload.into),
            "format": "html",
        });
        let mut request = wire::json(Method::Post, &format!("{url}/translate"), &body);
        if let (Some(key), Some(fields)) = (&self.key, body.as_object_mut()) {
            // The key is in the body, which is then shown by its length alone.
            fields.insert("api_key".to_owned(), json!(key.secret().expose()));
            request = request.sealed_body(body.to_string());
        }
        let reply = self.send(request).await?;
        each(marked.len(), |index| {
            wire::text(&reply, &["translatedText", &index.to_string()])
        })
    }
}

/// The `count` texts `text` finds in an answer, by their index.
fn each<'v>(count: usize, text: impl Fn(usize) -> Option<&'v str>) -> Result<Vec<String>, Failed> {
    (0..count)
        .map(|index| {
            text(index).map(str::to_owned).ok_or_else(|| {
                let what = format!("the answer has no text {}", index + 1);
                Failed::from(EngineError::Malformed(what))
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
/// variety, Chinese by its script, which CLDR knows of a region that a locale
/// names alone.
fn deepl_target(locale: &Locale) -> String {
    let region = locale.region().unwrap_or_default().to_ascii_uppercase();
    let script = || {
        let likely = locale.maximize();
        let likely = likely.as_ref().unwrap_or(locale);
        likely.script().unwrap_or_default().to_ascii_uppercase()
    };
    match (language(locale).as_str(), region.as_str()) {
        ("en", "GB") => "EN-GB".to_owned(),
        ("en", _) => "EN-US".to_owned(),
        ("pt", "BR") => "PT-BR".to_owned(),
        ("pt", _) => "PT-PT".to_owned(),
        ("zh", _) if script() == "HANT" => "ZH-HANT".to_owned(),
        ("zh", _) => "ZH-HANS".to_owned(),
        (other, _) => other.to_ascii_uppercase(),
    }
}

#[cfg(test)]
mod tests;
