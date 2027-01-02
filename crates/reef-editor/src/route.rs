//! The address of each page, read and written: the paths `reef-server`
//! answers the editor at (`reef_server::pages::PATHS`).

use lunarlight_http::form::{Form, Limits};
use lunarlight_http::percent::decode;
use lunarlight_secret::Secret;

use crate::api::{Link, Place, escaped};
use crate::queue::Narrowed;

/// A page of the editor.
#[derive(Debug, Clone)]
pub enum Route {
    /// Where somebody arrives: the first language there is.
    Home,
    /// Where they choose how to sign in.
    SignIn {
        /// Why the provider they came back from did not sign them in, as the
        /// sign-in says it in a word.
        refused: Option<String>,
    },
    /// What a link opens: whom it signs in, and the button that does.
    Followed {
        /// Which link.
        link: Link,
        /// Its token, or none where the address has it no more.
        token: Option<Secret<String>>,
    },
    /// The invites an admin sees, makes and revokes.
    Invites,
    /// The access keys somebody makes for an assistant.
    Keys,
    /// The passkeys somebody signs in with.
    Passkeys,
    /// The messages of a language.
    Queue {
        /// The language.
        locale: String,
        /// Those looked for.
        narrowed: Narrowed,
    },
    /// A message.
    Message {
        /// Which.
        place: Place,
        /// What its queue was narrowed to, which the messages before and
        /// after it are looked for by.
        narrowed: Narrowed,
    },
    /// None there is.
    Nowhere,
}

impl Route {
    /// The page at `path`, with the `query` and the `fragment` of its
    /// address as a browser says them: after their `?` and `#`, which either
    /// may begin with.
    #[must_use]
    pub fn read(path: &str, query: &str, fragment: &str) -> Self {
        let query = query.trim_start_matches('?').as_bytes();
        let query = Form::read(query, Limits::new()).ok();
        let said = |name: &str| {
            let mut values = query.iter().flat_map(|query| query.all(name));
            values.next().map(|value| value.expose().clone())
        };
        let narrowed = || Narrowed {
            state: said("state"),
            find: said("find").unwrap_or_default(),
        };
        let token = |token: Option<String>| token.filter(|token| !token.is_empty());
        let mut parts = path.trim_start_matches('/').splitn(2, '/');
        let (page, locale) = (parts.next().unwrap_or_default(), parts.next());
        let locale = locale.map(|locale| String::from_utf8_lossy(&decode(locale)).into_owned());
        match (page, locale) {
            ("", None) => Self::Home,
            ("sign-in", None) => match token(said("token")) {
                Some(token) => Self::Followed {
                    link: Link::Mailed,
                    token: Some(Secret::new(token)),
                },
                None => Self::SignIn {
                    refused: said("refused"),
                },
            },
            ("invite", None) => Self::Followed {
                link: Link::Invite,
                token: token(Some(fragment.trim_start_matches('#').to_owned())).map(Secret::new),
            },
            ("invites", None) => Self::Invites,
            ("keys", None) => Self::Keys,
            ("passkeys", None) => Self::Passkeys,
            ("queue", Some(locale)) => Self::Queue {
                locale,
                narrowed: narrowed(),
            },
            ("message", Some(locale)) => match (said("path"), said("key")) {
                (Some(path), Some(key)) => Self::Message {
                    place: Place { locale, path, key },
                    narrowed: narrowed(),
                },
                _ => Self::Nowhere,
            },
            _ => Self::Nowhere,
        }
    }

    /// Its address. A link's token is never written in one: it is taken from
    /// the address bar as it is read, and is nowhere after.
    #[must_use]
    pub fn href(&self) -> String {
        match self {
            Self::Home | Self::Nowhere => "/".to_owned(),
            Self::SignIn { .. }
            | Self::Followed {
                link: Link::Mailed, ..
            } => "/sign-in".to_owned(),
            Self::Followed {
                link: Link::Invite, ..
            } => "/invite".to_owned(),
            Self::Invites => "/invites".to_owned(),
            Self::Keys => "/keys".to_owned(),
            Self::Passkeys => "/passkeys".to_owned(),
            Self::Queue { locale, narrowed } => {
                queried(&format!("/queue/{}", escaped(locale)), &[], narrowed)
            }
            Self::Message { place, narrowed } => queried(
                &format!("/message/{}", escaped(&place.locale)),
                &[("path", &place.path), ("key", &place.key)],
                narrowed,
            ),
        }
    }

    /// Whether its address holds a token, which is taken out of it.
    #[must_use]
    pub const fn carries(&self) -> bool {
        matches!(self, Self::Followed { token: Some(_), .. })
    }

    /// Whether it is where somebody signs in.
    #[must_use]
    pub const fn signs_in(&self) -> bool {
        matches!(self, Self::SignIn { .. } | Self::Followed { .. })
    }

    /// The language it is in, where it is in one.
    #[must_use]
    pub fn locale(&self) -> Option<&str> {
        match self {
            Self::Queue { locale, .. } => Some(locale),
            Self::Message { place, .. } => Some(&place.locale),
            _ => None,
        }
    }
}

/// `path` with a query of `fields` and of what `narrowed` looks for.
fn queried(path: &str, fields: &[(&str, &String)], narrowed: &Narrowed) -> String {
    let state = narrowed.state.as_ref().map(|state| ("state", state));
    let find = Some(("find", &narrowed.find)).filter(|(_, find)| !find.is_empty());
    let fields = fields.iter().copied().chain(state).chain(find);
    let query: Vec<String> = fields
        .map(|(name, value)| format!("{name}={}", escaped(value)))
        .collect();
    if query.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", query.join("&"))
    }
}

#[cfg(test)]
mod tests;
