//! Signing in at a provider: GitHub, GitLab or Forgejo, or any `OpenID`
//! provider.
//!
//! The state, the PKCE verifier and the nonce of each sign-in, the exchange of
//! its code, an ID token and the keys it is checked with are
//! `lunarlight-signin`'s and `lunarlight-oauth`'s; whose account a forge's
//! token is, and which address the forge says is verified, is
//! `lunarlight-forge`'s. What is here is which provider is asked for what, and
//! what becomes of whoever comes back.

use std::fmt;
use std::sync::Arc;

use lunarlight_forge::{Api, Forge, Token, api_at, identity_scopes};
use lunarlight_http::base::host_and_port;
use lunarlight_http::{Base, DynHttp, Http as _, Plain, SetCookie};
use lunarlight_moth::{Peer, Response};
use lunarlight_oauth::vendors::forge::Instance;
use lunarlight_oauth::{Client, Metadata, ProviderKeys, WellKnown};
use lunarlight_secret::Secret;
use lunarlight_signin::{Callback, Provider, SignInRefusal, SignedIn};
use lunarlight_webhook::openid::Rules;
use reef_config::{ProviderAt, SignIn, SignInProvider};

use crate::gate::{Ports, Unready};

/// The endpoints a sign-in at an `OpenID` provider asks. No other is read, so
/// none that is written wrong keeps anybody out.
const ENDPOINTS: [&str; 4] = [
    "authorization_endpoint",
    "token_endpoint",
    "jwks_uri",
    USER_INFO,
];

/// Where a provider may say what its ID token leaves out.
const USER_INFO: &str = "userinfo_endpoint";

/// The claims that say whose address somebody has.
const EMAIL: &str = "email";
const VERIFIED: &str = "email_verified";

/// How a client proves itself in Basic, as the metadata names it.
const BASIC: &str = "client_secret_basic";

/// How it does in the body.
const POST: &str = "client_secret_post";

/// What a provider answers for somebody who would not sign in there (RFC 6749,
/// section 4.1.2.1). Any other word is of how the editor asked.
const CANCELLED: &str = "access_denied";

/// Who a forge is told is asking.
const AGENT: &str = "reef";

/// How a provider is reached.
pub struct Reach {
    /// The secret of the application at the provider. It is sent to the host
    /// of the provider's token endpoint and to no other.
    pub secret: Secret<String>,
    /// The client every request to it goes through, behind the policy of
    /// `lunarlight-egress`.
    pub http: Arc<dyn DynHttp + Send>,
}

impl fmt::Debug for Reach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reach").finish_non_exhaustive()
    }
}

/// What is told why somebody could not be signed in.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// A provider people sign in at.
pub(crate) struct Door {
    way: SignIn,
    name: String,
    flow: Provider,
    vouches: Vouches,
    http: Arc<dyn DynHttp + Send>,
    log: Log,
}

/// What says whose account somebody signed in to.
enum Vouches {
    /// The forge's API, at the address beside it, asked with the token.
    Account(Forge, String),
    /// The ID token, signed with one of these keys.
    IdToken(Box<ProviderKeys>),
}

/// The path a browser is sent to a provider from.
fn path(way: SignIn) -> String {
    format!("/auth/with/{}", way.name())
}

impl Door {
    /// The provider of `way` that `provider` describes, reached by `reach`,
    /// for the editor at the origin and with the prefix in the store that
    /// `place` names.
    pub(crate) async fn open(
        way: SignIn,
        provider: &SignInProvider,
        reach: Reach,
        (url, prefix): (&str, &str),
        log: Log,
    ) -> Result<Self, Unready> {
        let Reach { secret, http } = reach;
        let back = format!("{url}{}/back", path(way));
        let known = (provider.client_id.as_str(), secret);
        let set_up = match &provider.at {
            ProviderAt::Forge(instance) => at_forge(instance, known, &back),
            ProviderAt::Issuer(issuer) => at_issuer(issuer, known, &back, &*http).await,
        };
        let (flow, vouches) = set_up.map_err(|why| Unready::Provider(way, why))?;
        // A cookie of its own holds a sign-in to the provider it was begun
        // at, so that no other's answer finishes it.
        let flow = flow.cookie(&format!("__Host-sign-in-{}", way.name()))?;
        Ok(Self {
            way,
            name: provider.name.clone(),
            flow: flow.prefix(prefix),
            vouches,
            http,
            log,
        })
    }

    pub(crate) const fn way(&self) -> SignIn {
        self.way
    }

    /// What the sign-in page calls it.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// The path a browser is sent to it from.
    pub(crate) fn path(&self) -> String {
        path(self.way)
    }

    /// The path it sends the browser back to.
    pub(crate) fn back(&self) -> String {
        format!("{}/back", self.path())
    }

    /// A sign-in begun from `peer`, which is held to a limit of them: the answer
    /// that sends the browser to the provider.
    pub(crate) async fn begin(
        &self,
        ports: &Ports,
        peer: Option<Peer>,
    ) -> Result<Response, SignInRefusal> {
        let Ports {
            kv, random, clock, ..
        } = ports;
        let client = peer.map(Peer::subject);
        let begun = self
            .flow
            .begin(&**kv, &**random, &**clock, client.as_deref());
        let begun = begun.await?;
        begun.response()
    }

    /// The address the provider says is verified of whoever came back with
    /// `callback`, and the cookie that takes the sign-in's name from their
    /// browser.
    pub(crate) async fn vouched(
        &self,
        ports: &Ports,
        callback: &Callback,
    ) -> Result<(String, SetCookie), Turned> {
        let Ports {
            kv,
            clock,
            verifier,
            ..
        } = ports;
        let http = &*self.http;
        let (signed_in, address) = match &self.vouches {
            Vouches::Account(forge, api) => {
                let none = lunarlight_crypto::JwkSet::default();
                let finished = self
                    .flow
                    .finish(&**kv, http, verifier, clock, callback, &none);
                let signed_in = finished.await?;
                let address = account(*forge, api, &signed_in, http).await?;
                (signed_in, address)
            }
            Vouches::IdToken(keys) => {
                let finished = self
                    .flow
                    .finish_kept(&**kv, http, verifier, clock, callback, keys);
                let signed_in = finished.await?;
                let address = claimed(&signed_in);
                (signed_in, address)
            }
        };
        let address = address.ok_or(Turned::Unverified)?;
        Ok((address, signed_in.cleared().clone()))
    }

    /// Tells the log why somebody was turned away, where that is something
    /// whoever runs the server can do something about. Nothing in it says who
    /// they are.
    pub(crate) fn log(&self, why: &Turned) {
        if let Some(said) = why.said() {
            (self.log)(&format!("signing in with `{}`: {said}", self.way.name()));
        }
    }
}

/// What `error` says.
fn text(error: impl fmt::Display) -> String {
    error.to_string()
}

/// A sign-in at the forge `instance`, as the client `known`: its id and its
/// secret.
fn at_forge(
    instance: &Instance,
    (id, secret): (&str, Secret<String>),
    back: &str,
) -> Result<(Provider, Vouches), String> {
    let forge = instance.forge();
    let api = api_at(forge, instance.base()).map_err(text)?;
    let client = Client::post(id, bound(secret, &instance.token_url())?);
    let (authorize, token) = (instance.authorize_url(), instance.token_url());
    let flow = Provider::new(client, &authorize, &token, back);
    let flow = flow.scope(&identity_scopes(forge).join(" "));
    Ok((flow, Vouches::Account(forge, api)))
}

/// A sign-in at the `OpenID` provider `issuer`, as it says of itself.
async fn at_issuer(
    issuer: &str,
    (id, secret): (&str, Secret<String>),
    back: &str,
    http: &(dyn DynHttp + Send),
) -> Result<(Provider, Vouches), String> {
    let unread = |why: String| {
        format!("`{issuer}` does not say how: {why}; look at `issuer` in `[editor.oidc]`")
    };
    let request = WellKnown::OpenIdConfiguration.request(issuer);
    let answer = http.send(request.map_err(text).map_err(unread)?).await;
    let answer = answer.map_err(text).map_err(unread)?;
    let metadata = Metadata::read_endpoints(&answer, issuer, &ENDPOINTS);
    let metadata = metadata.map_err(text).map_err(unread)?;
    let keys = ProviderKeys::new(&metadata).map_err(text).map_err(unread)?;
    let (Some(authorize), Some(token)) =
        (metadata.authorization_endpoint(), metadata.token_endpoint())
    else {
        return Err(unread(text(
            "it names no authorization or no token endpoint",
        )));
    };
    let secret = bound(secret, token)?;
    // Basic is what a provider takes that says nothing of it (OpenID Connect
    // Discovery 1.0, section 3).
    let takes = metadata.supported("token_endpoint_auth_methods_supported");
    let takes = |method: &str| takes.is_none_or(|all| all.iter().any(|one| one == method));
    let client = if takes(BASIC) {
        Client::basic(id, secret)
    } else if takes(POST) {
        Client::post(id, secret)
    } else {
        return Err(unread(text("it takes no client's secret")));
    };
    let mut flow = Provider::new(client, authorize, token, back)
        .scope("email")
        .openid(Rules::new(issuer, id));
    if let Some(endpoint) = metadata.endpoint(USER_INFO) {
        flow = flow.user_info(endpoint, &[EMAIL, VERIFIED]);
    }
    if metadata.iss_parameter() {
        flow = flow.issuer(issuer);
    }
    Ok((flow, Vouches::IdToken(Box::new(keys))))
}

/// The host of `url`, and the same with its port where it has one.
fn parted(url: &str) -> Result<(String, String), String> {
    let unfit = |why: String| format!("no secret is sent to its address: {why}");
    let origin = Base::endpoint(url, Plain::Refused)
        .map_err(text)
        .map_err(unfit)?;
    let origin = origin.origin();
    let authority = origin.trim_start_matches("https://");
    let (host, _) = host_and_port(authority).map_err(text).map_err(unfit)?;
    Ok((host.to_owned(), authority.to_owned()))
}

/// `secret`, sent to the host of `url` and to no other.
fn bound(secret: Secret<String>, url: &str) -> Result<Secret<String>, String> {
    let (host, _) = parted(url)?;
    secret.only_to([host]).map_err(text)
}

/// The address `forge` says is verified of the account whose token `signed_in`
/// holds, as its API at `api` answers it.
async fn account(
    forge: Forge,
    api: &str,
    signed_in: &SignedIn,
    http: &(dyn DynHttp + Send),
) -> Result<Option<String>, Turned> {
    let token = signed_in.token().access_token().clone();
    let token = bound(token, api).map_err(Turned::Unread)?;
    let asked =
        Api::at(forge, api).and_then(|api| api.identified(AGENT).token(Token::Access(token)));
    let asked = asked.map_err(text).map_err(Turned::Unread)?;
    let found = lunarlight_http::run(asked.identity(), http).await;
    let found = found.map_err(text).map_err(Turned::Unread)?;
    Ok(found.email().map(str::to_owned))
}

/// The address the provider says is verified of whom `signed_in` is: as the ID
/// token has it, or else as the `UserInfo` endpoint does. Both claims are one's:
/// the address of the one is not verified by the other.
fn claimed(signed_in: &SignedIn) -> Option<String> {
    let verified = |claim: &dyn Fn(&str) -> Option<String>| {
        let said = claim(VERIFIED)?;
        claim(EMAIL).filter(|_| said == "true")
    };
    let token = signed_in.id_token()?;
    if token.claim(VERIFIED).is_some() && token.claim(EMAIL).is_some() {
        return verified(&|name| token.claim(name));
    }
    let told = signed_in.user_info()?;
    verified(&|name| told.claim(name).map(str::to_owned))
}

/// Why whoever came back from a provider is not signed in.
#[derive(Debug)]
pub(crate) enum Turned {
    /// The sign-in could not be begun or finished.
    Refused(SignInRefusal),
    /// The forge did not say whose account it is.
    Unread(String),
    /// The provider says of no address that it is verified.
    Unverified,
    /// Nobody `reef.toml` names has the address.
    Unnamed,
}

impl From<SignInRefusal> for Turned {
    fn from(refusal: SignInRefusal) -> Self {
        Self::Refused(refusal)
    }
}

impl Turned {
    /// The page to sign in on, told why in one word. An address that is not
    /// verified and one nobody here has are told alike.
    pub(crate) const fn page(&self) -> &'static str {
        match self {
            Self::Unverified | Self::Unnamed => "/sign-in?refused=nobody",
            Self::Refused(SignInRefusal::Denied { .. }) => "/sign-in?refused=denied",
            Self::Refused(
                SignInRefusal::NoFlow
                | SignInRefusal::FlowExpired
                | SignInRefusal::State
                | SignInRefusal::Callback { .. },
            ) => "/sign-in?refused=again",
            Self::Refused(SignInRefusal::Throttled { .. }) => "/sign-in?refused=often",
            Self::Refused(
                SignInRefusal::Store { .. }
                | SignInRefusal::Unrandom
                | SignInRefusal::Setting { .. },
            ) => "/sign-in?refused=here",
            Self::Refused(_) | Self::Unread(_) => "/sign-in?refused=provider",
        }
    }

    /// What the log is told of it, or nothing for what somebody's browser did
    /// by itself.
    fn said(&self) -> Option<String> {
        match self {
            Self::Unverified => Some("the provider says of no address that it is verified".into()),
            Self::Unnamed => Some("`[editor.people]` names nobody with the address".into()),
            Self::Unread(why) => Some(format!("the account could not be read: {why}")),
            Self::Refused(SignInRefusal::Denied { code }) => code
                .as_deref()
                .filter(|code| *code != CANCELLED)
                .map(|code| format!("the provider refused: {code}")),
            Self::Refused(
                SignInRefusal::NoFlow
                | SignInRefusal::FlowExpired
                | SignInRefusal::State
                | SignInRefusal::Callback { .. }
                | SignInRefusal::Throttled { .. },
            ) => None,
            Self::Refused(refusal) => {
                let cause = refusal.cause().map(|cause| format!(" ({cause})"));
                Some(format!("{refusal}{}", cause.unwrap_or_default()))
            }
        }
    }
}

#[cfg(test)]
mod tests;
