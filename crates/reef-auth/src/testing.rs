//! What the tests share: the sign-in of a project over a store in memory,
//! and a request answered by it.

use std::sync::Arc;

use http::{Method, Request, StatusCode};
use lunarlight_crypto::SharedKey;
use lunarlight_crypto_rustcrypto::RustCrypto;
use lunarlight_moth::{App, Holds, TestHost};
use lunarlight_rand::Undrawn;
use lunarlight_secret::Secret;
use lunarlight_signin::{Csrf, LinkMail, Notice, Notices, Outbox, Unsent};
use lunarlight_store::CurrentKv;
use lunarlight_testkit::{FakeClock, FakeKv, FakeNotices, FakeRandom, answered};
use lunarlight_token::{Keys, Signing};
use reef_config::Config;
use reef_store::Space;
use serde_json::Value;

use crate::{Gate, Ports};

pub(crate) const URL: &str = "https://translate.example";

pub(crate) const NOW: &str = "2026-12-26T10:00:00Z";

/// A project of Dutch and German: Ada runs it, Bo runs its Dutch, Cy
/// translates its German, and Di holds no role.
pub(crate) const PEOPLE: &str = "\
[editor]
auth = [\"magic-link\", \"invite\"]
[editor.people.ada]
email = \"ada@example.test\"
roles = [\"admin\"]
[editor.people.bo]
email = \"bo@example.test\"
locales = { nl = [\"admin\"] }
[editor.people.cy]
email = \"cy@example.test\"
locales = { de = [\"translator\"] }
[editor.people.di]
email = \"di@example.test\"
";

pub(crate) fn config(more: &str) -> Config {
    let text = format!("[project]\nsource = \"en\"\nlocales = [\"nl\", \"de\"]\n{more}");
    reef_config::read("reef.toml", &text).unwrap()
}

/// The links the sign-in mailed, each with the address it went to.
#[derive(Debug, Default)]
pub(crate) struct Mailed(FakeNotices);

impl Notices for Mailed {
    async fn send(&self, notice: Notice) -> Result<(), Unsent> {
        self.0.send(notice).await
    }
}

impl Mailed {
    /// Whom a link was mailed to, each once more for each.
    pub(crate) fn to(&self) -> Vec<String> {
        let mailed = self.0.sent();
        mailed
            .iter()
            .map(|notice| notice.address().to_owned())
            .collect()
    }

    /// The token of the last link, as the page it opens reads it.
    pub(crate) fn token(&self) -> String {
        let sent = self.0.sent();
        let link = sent
            .last()
            .and_then(Notice::letter)
            .unwrap()
            .link()
            .expose();
        let token = link.strip_prefix(&format!("{URL}/sign-in?token="));
        token.unwrap().to_owned()
    }
}

/// What the application of these tests holds.
#[derive(Debug)]
pub(crate) struct Context(pub(crate) Csrf);

impl Holds<Csrf> for Context {
    fn part(&self) -> Csrf {
        self.0.clone()
    }
}

/// What the sign-in stands on, which outlives one start of it.
#[derive(Clone)]
pub(crate) struct Ground {
    pub(crate) kv: Arc<FakeKv>,
    pub(crate) clock: FakeClock,
    pub(crate) mailed: Arc<Mailed>,
    pub(crate) random: Arc<FakeRandom>,
}

impl Ground {
    pub(crate) fn new() -> Self {
        Self {
            kv: Arc::default(),
            clock: FakeClock::at(NOW.parse().unwrap()),
            mailed: Arc::default(),
            random: Arc::new(FakeRandom::seeded(7)),
        }
    }

    pub(crate) fn ports(&self) -> Ports {
        let key = || SharedKey::new(Secret::named("KEY", vec![7; 32])).unwrap();
        Ports {
            url: URL.to_owned(),
            space: Space::new("app"),
            kv: Arc::new(CurrentKv::new(Arc::clone(&self.kv))),
            clock: Arc::new(self.clock.clone()),
            random: Arc::clone(&self.random) as _,
            signing: Signing::hmac("k-1", key()).unwrap(),
            keys: Keys::new().hmac("k-1", key()).unwrap(),
            signer: Arc::new(RustCrypto::new(Undrawn)),
            verifier: Arc::new(RustCrypto::new(Undrawn)),
            outbox: Outbox::new(Arc::clone(&self.mailed), |_| ()),
            mail: LinkMail::new("Sign in", "Follow {link}").unwrap(),
        }
    }

    /// The application of a project with `more` in its `reef.toml`.
    pub(crate) fn host(&self, more: &str) -> Host {
        over(more, self.ports())
    }
}

/// The same over `ports`.
pub(crate) fn over(more: &str, ports: Ports) -> Host {
    hosted(Gate::new(&config(more), ports).unwrap())
}

/// The application `gate` signs people in to.
pub(crate) fn hosted(gate: Gate) -> Host {
    let app = App::new(Context(gate.csrf()));
    Host(
        answered(TestHost::start(gate.guard(app).unwrap()))
            .unwrap()
            .unwrap(),
    )
}

/// What a request was answered with. It shows nothing of itself: the cookie
/// is a session's.
pub(crate) struct Told {
    pub(crate) status: StatusCode,
    pub(crate) body: Value,
    /// The cookie it sets, as a browser sends it back.
    pub(crate) cookie: Option<String>,
    /// Where it sends the browser on to.
    pub(crate) location: Option<String>,
}

impl Told {
    /// Its status, and the code of its problem or of `lunarlight-signin`'s
    /// refusal, which is answered without one.
    pub(crate) fn refused(&self) -> (u16, &str) {
        let code = self.body["code"].as_str().unwrap_or_default();
        (self.status.as_u16(), code)
    }
}

pub(crate) struct Host(pub(crate) TestHost<Context>);

impl Host {
    /// `body` posted to `path` from a page of the editor, or `path` read
    /// where there is none, by whoever `cookie` is of.
    pub(crate) fn ask(&self, path: &str, body: Option<Value>, cookie: &str) -> Told {
        self.from(URL, path, body, cookie)
    }

    pub(crate) fn from(&self, origin: &str, path: &str, body: Option<Value>, cookie: &str) -> Told {
        let method = if body.is_some() {
            Method::POST
        } else {
            Method::GET
        };
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("host", "translate.example")
            .header("origin", origin);
        if body.is_some() {
            request = request.header("content-type", "application/json");
        }
        if !cookie.is_empty() {
            request = request.header("cookie", cookie);
        }
        let body = body.map(|body| body.to_string()).unwrap_or_default();
        let request = request.body(body.into_bytes()).unwrap();
        let response = answered(self.0.answer(request)).unwrap();
        let cookie = response.headers().get("set-cookie");
        let cookie = cookie.map(|set| set.to_str().unwrap().split(';').next().unwrap().to_owned());
        let location = response.headers().get("location");
        let location = location.map(|to| to.to_str().unwrap().to_owned());
        Told {
            location,
            status: response.status(),
            body: serde_json::from_slice(response.body()).unwrap_or_default(),
            cookie,
        }
    }

    /// The cookie of a session of whoever signs in by `email`, by the link
    /// they are mailed.
    pub(crate) fn sign_in(&self, ground: &Ground, email: &str) -> String {
        let asked = self.ask(
            "/auth/link",
            Some(serde_json::json!({ "email": email })),
            "",
        );
        assert_eq!(asked.status, 202);
        let token = serde_json::json!({ "token": ground.mailed.token() });
        let opened = self.ask("/auth/link/open", Some(token), "");
        assert_eq!(opened.status, 204);
        opened.cookie.unwrap()
    }

    /// The id and the token of the invite `wanted`, made by `cookie`'s.
    pub(crate) fn invite(&self, wanted: Value, cookie: &str) -> (String, String) {
        let made = self.ask("/api/invites", Some(wanted), cookie);
        assert_eq!(made.status, 201, "{}", made.body);
        let link = made.body["link"].as_str().unwrap();
        let token = link.strip_prefix(&format!("{URL}/invite#")).unwrap();
        let id = made.body["invite"]["id"].as_str().unwrap();
        (id.to_owned(), token.to_owned())
    }

    /// The id of whoever `cookie` is of now, where it is of anybody.
    pub(crate) fn who(&self, cookie: &str) -> Option<String> {
        let me = self.ask("/auth/me", None, cookie);
        me.body["id"].as_str().map(str::to_owned)
    }
}
