//! Signing in at a provider, over the whole application and a provider that
//! answers as a test says.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use lunarlight_crypto::{Algorithm, Jwk, JwkSet, PrivateKey, SigningKey, encode_base64url};
use lunarlight_crypto_rustcrypto::RustCrypto;
use lunarlight_http::form::{Form, Limits};
use lunarlight_http::{Headers, Http, HttpError, Method, Request, Response as Answer};
use lunarlight_moth::App;
use lunarlight_moth_auth::SWEEP_JOB;
use lunarlight_rand::Undrawn;
use lunarlight_secret::SecretText;
use lunarlight_store::{Kv as _, PageSize, StoreError};
use lunarlight_testkit::{ScriptedHttp, answered};
use serde_json::{Value, json};

use super::*;
use crate::Gate;
use crate::testing::{Context, Ground, Host, PEOPLE, Told, URL, config, hosted};

const ISSUER: &str = "https://id.example";
const SECRET: &str = "s3cr3t-of-the-client";
const TOKEN: &str = "t0ken-of-ada";

/// What answers for every provider: the script of the moment.
#[derive(Default)]
struct Line(Mutex<Arc<ScriptedHttp>>);

impl Line {
    /// From now on `script` answers.
    fn now(&self, script: ScriptedHttp) -> Arc<ScriptedHttp> {
        let script = Arc::new(script);
        *self.0.lock().unwrap() = Arc::clone(&script);
        script
    }
}

impl Http for Line {
    async fn send(&self, request: Request) -> Result<Answer, HttpError> {
        let script = Arc::clone(&self.0.lock().unwrap());
        script.send(request).await
    }
}

/// An editor whose people sign in at providers.
struct Scene {
    ground: Ground,
    line: Arc<Line>,
    log: Arc<Mutex<Vec<String>>>,
    host: Host,
}

/// `[editor]` offering `auth`, with `more` in it and the people of the tests.
fn offering(auth: &str, more: &str) -> String {
    let people = PEOPLE.replace("[\"magic-link\", \"invite\"]", auth);
    format!("{people}{more}")
}

const GITHUB: &str = "[editor.github]\nclient_id = \"reef-1\"\n";

const OIDC: &str = "[editor.oidc]\nclient_id = \"reef-1\"\nissuer = \"https://id.example\"\n";

/// What reaches each of the four providers, over `line`.
fn reaches(line: &Arc<Line>) -> BTreeMap<SignIn, Reach> {
    let reach = |way| {
        let secret = Secret::named("SECRET", SECRET.to_owned());
        let http = Arc::clone(line) as Arc<dyn DynHttp + Send>;
        (way, Reach { secret, http })
    };
    SignIn::PROVIDED.into_iter().map(reach).collect()
}

/// The sign-in of a project with `more` in its `reef.toml`, over `line`.
fn reached(
    ground: &Ground,
    line: &Arc<Line>,
    log: &Arc<Mutex<Vec<String>>>,
    more: &str,
) -> Result<Gate, Unready> {
    let config = config(more);
    let log = Arc::clone(log);
    let gate = Gate::new(&config, ground.ports()).unwrap();
    let said = move |line: &str| log.lock().unwrap().push(line.to_owned());
    answered(gate.reach(&config, reaches(line), Arc::new(said))).unwrap()
}

impl Scene {
    fn new(more: &str, script: ScriptedHttp) -> Self {
        Self::over(Ground::new(), more, script)
    }

    fn over(ground: Ground, more: &str, script: ScriptedHttp) -> Self {
        let (line, log) = (Arc::new(Line::default()), Arc::default());
        let script = line.now(script);
        let host = hosted(reached(&ground, &line, &log, more).unwrap());
        script.finish().unwrap();
        Self {
            ground,
            line,
            log,
            host,
        }
    }

    /// An editor that offers `oidc` alone, at a provider that says `more` of
    /// itself.
    fn oidc(more: &Value) -> Self {
        Self::new(&offering("[\"oidc\"]", OIDC), described(more))
    }

    /// A sign-in begun with `way`: its cookie, and what the provider is asked
    /// with, each parameter by its name.
    fn begin(&self, way: &str) -> (String, BTreeMap<String, String>, String) {
        let begun = self.host.ask(&format!("/auth/with/{way}"), None, "");
        assert_eq!(begun.status, 303, "{}", begun.body);
        let location = begun.location.unwrap();
        let (endpoint, query) = location.split_once('?').unwrap();
        let asked = Form::read(query.as_bytes(), Limits::new()).unwrap();
        let asked = asked
            .fields()
            .map(|(name, value)| (name.to_owned(), value.expose().clone()))
            .collect();
        (begun.cookie.unwrap(), asked, endpoint.to_owned())
    }

    /// The browser of `cookie` back from the provider of `way` with `query`.
    fn back(&self, way: &str, query: &str, cookie: &str) -> Told {
        let path = format!("/auth/with/{way}/back?{query}");
        self.host.ask(&path, None, cookie)
    }

    /// A sign-in at the forge of `way`, whose answers `script` has.
    fn forge(&self, way: &str, script: ScriptedHttp) -> Told {
        let (cookie, asked, _) = self.begin(way);
        self.line.now(script);
        self.back(way, &format!("code=c0de&state={}", asked["state"]), &cookie)
    }

    /// A sign-in at the `OpenID` provider, whose ID token says `claims` beside
    /// what every one does, signed with the key of `seed`; and then what
    /// `keys` answers.
    fn openid(&self, claims: &Value, seed: u8, keys: Option<&[u8]>) -> (Told, Arc<ScriptedHttp>) {
        self.openid_told(claims, seed, keys, None)
    }

    /// The same, where the provider's `UserInfo` endpoint is asked and answers
    /// `told`.
    fn openid_told(
        &self,
        claims: &Value,
        seed: u8,
        keys: Option<&[u8]>,
        told: Option<&Value>,
    ) -> (Told, Arc<ScriptedHttp>) {
        let (cookie, asked, _) = self.begin("oidc");
        let token = id_token(self, claims, &asked["nonce"], seed);
        let grant = json!({
            "access_token": TOKEN, "token_type": "Bearer", "id_token": token,
        });
        let mut script = ScriptedHttp::default().answering(
            Method::Post,
            format!("{ISSUER}/token"),
            answer(200, &grant),
        );
        if let Some(seeds) = keys {
            let keys: Value = serde_json::from_str(&published(seeds).to_json()).unwrap();
            script = script.answering(Method::Get, format!("{ISSUER}/keys"), answer(200, &keys));
        }
        if let Some(told) = told {
            let at = format!("{ISSUER}/me");
            script = script.answering(Method::Get, at, answer(200, told));
        }
        let script = self.line.now(script);
        let query = format!("code=c0de&state={}&iss={ISSUER}", asked["state"]);
        let told = self.back("oidc", &query, &cookie);
        script.finish().unwrap();
        (told, script)
    }

    fn logged(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.lock().unwrap())
    }
}

/// That `told` turned somebody away for `why`, with no session.
#[track_caller]
fn turned(told: &Told, why: &str) {
    let page = format!("/sign-in?refused={why}");
    assert_eq!(
        (told.status.as_u16(), told.location.as_deref()),
        (303, Some(page.as_str()))
    );
    assert_eq!(told.cookie, None);
    assert_eq!(told.body, Value::Null);
}

fn answer(status: u16, body: &Value) -> Answer {
    Answer::new(status, Headers::new(), body.to_string())
}

/// The `OpenID` provider, asked what it says of itself: its endpoints, and
/// `more`.
fn described(more: &Value) -> ScriptedHttp {
    let mut document = json!({
        "issuer": ISSUER,
        "authorization_endpoint": format!("{ISSUER}/authorize"),
        "token_endpoint": format!("{ISSUER}/token"),
        "jwks_uri": format!("{ISSUER}/keys"),
    });
    let members = document.as_object_mut().unwrap();
    members.extend(more.as_object().unwrap().clone());
    members.retain(|_, value| !value.is_null());
    ScriptedHttp::default().answering(
        Method::Get,
        format!("{ISSUER}/.well-known/openid-configuration"),
        answer(200, &document),
    )
}

/// An Ed25519 key of the provider's, from a seed of 32 of `seed`, in RFC
/// 8410's PKCS#8, so that no private key is written down.
fn key(seed: u8) -> PrivateKey {
    let mut der = vec![
        0x30, 0x2e, 2, 1, 0, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20,
    ];
    der.extend([seed; 32]);
    PrivateKey::from_pkcs8(Secret::new(der)).unwrap()
}

/// The public halves of the keys of `seeds`, as the provider publishes them.
fn published(seeds: &[u8]) -> JwkSet {
    let half = |seed: &u8| {
        let public = RustCrypto::new(Undrawn).public_half(&key(*seed)).unwrap();
        Jwk::public_of(public)
            .unwrap()
            .with_id(&format!("key-{seed}"))
    };
    JwkSet::of(seeds.iter().map(half))
}

/// An ID token issued now for five minutes, with `claims` over what it says.
fn id_token(scene: &Scene, claims: &Value, nonce: &str, seed: u8) -> String {
    use lunarlight_clock::Clock as _;
    let now = scene.ground.clock.now().as_second();
    let mut said = json!({
        "iss": ISSUER, "sub": "person-1", "aud": "reef-1", "iat": now, "exp": now + 300,
        "nonce": nonce, "email": "ada@example.test", "email_verified": true,
    });
    let members = said.as_object_mut().unwrap();
    members.extend(claims.as_object().unwrap().clone());
    members.retain(|_, value| !value.is_null());
    let head = json!({ "alg": "EdDSA", "kid": format!("key-{seed}") });
    let input = [head, said]
        .map(|part| encode_base64url(part.to_string().as_bytes()))
        .join(".");
    let signature = RustCrypto::new(Undrawn)
        .signed(
            Algorithm::Ed25519,
            SigningKey::Private(&key(seed)),
            input.as_bytes(),
        )
        .unwrap();
    format!("{input}.{}", encode_base64url(&signature))
}

/// A forge whose token endpoint is `token`, and whose API at `api` answers the
/// account's address as `email`, verified or not.
fn account(forge: Forge, token: &str, api: &str, email: &str, verified: bool) -> ScriptedHttp {
    let grant = json!({ "access_token": TOKEN, "token_type": "bearer" });
    let script = ScriptedHttp::default().answering(Method::Post, token, answer(200, &grant));
    let listed = json!([
        { "email": "other@example.test", "primary": false, "verified": true },
        { "email": email, "primary": true, "verified": verified },
    ]);
    // The public address of the account is one its holder typed.
    let mut person = json!({ "id": 7, "login": "ada", "name": "ada", "email": "ada@example.test" });
    let emails = match forge {
        Forge::GitHub => format!("{api}/user/emails?per_page=100"),
        Forge::Forgejo => format!("{api}/user/emails"),
        Forge::GitLab => {
            let confirmed = verified.then_some("2026-01-01T00:00:00Z");
            person = json!({
                "id": 7, "username": "ada", "name": "ada", "email": email,
                "confirmed_at": confirmed,
            });
            return script.answering(Method::Get, format!("{api}/user"), answer(200, &person));
        }
    };
    script
        .answering(Method::Get, format!("{api}/user"), answer(200, &person))
        .answering(Method::Get, emails, answer(200, &listed))
}

/// GitHub, whose account's address is `email`.
fn github(email: &str, verified: bool) -> ScriptedHttp {
    let token = "https://github.com/login/oauth/access_token";
    account(
        Forge::GitHub,
        token,
        "https://api.github.com",
        email,
        verified,
    )
}

#[test]
fn whoever_a_forge_vouches_for_is_signed_in_as_whom_reef_toml_names() {
    let own = |way: &str, url: &str| {
        let more = format!(
            "[editor.{way}]\nclient_id = \"reef-1\"\nurl = \"{url}\"\nconfirms_email = true\n"
        );
        offering(&format!("[\"{way}\"]"), &more)
    };
    for (way, forge, toml, authorize, token, api, scope) in [
        (
            "github",
            Forge::GitHub,
            offering("[\"github\"]", GITHUB),
            "https://github.com/login/oauth/authorize",
            "https://github.com/login/oauth/access_token",
            "https://api.github.com",
            "read:user user:email",
        ),
        (
            "github",
            Forge::GitHub,
            own("github", "https://github.example"),
            "https://github.example/login/oauth/authorize",
            "https://github.example/login/oauth/access_token",
            "https://github.example/api/v3",
            "read:user user:email",
        ),
        (
            "gitlab",
            Forge::GitLab,
            own("gitlab", "https://git.example:8443/"),
            "https://git.example:8443/oauth/authorize",
            "https://git.example:8443/oauth/token",
            "https://git.example:8443/api/v4",
            "read_user",
        ),
        (
            "gitlab",
            Forge::GitLab,
            own("gitlab", "https://example.com/gitlab"),
            "https://example.com/gitlab/oauth/authorize",
            "https://example.com/gitlab/oauth/token",
            "https://example.com/gitlab/api/v4",
            "read_user",
        ),
        (
            "forgejo",
            Forge::Forgejo,
            own("forgejo", "https://git.example"),
            "https://git.example/login/oauth/authorize",
            "https://git.example/login/oauth/access_token",
            "https://git.example/api/v1",
            "read:user",
        ),
    ] {
        let scene = Scene::new(&toml, ScriptedHttp::default());
        let (cookie, asked, endpoint) = scene.begin(way);
        assert_eq!(endpoint, authorize);
        assert!(cookie.starts_with(&format!("__Host-sign-in-{way}=")));
        let back = format!("{URL}/auth/with/{way}/back");
        for (name, value) in [
            ("client_id", "reef-1"),
            ("redirect_uri", back.as_str()),
            ("response_type", "code"),
            ("scope", scope),
            ("code_challenge_method", "S256"),
        ] {
            assert_eq!(asked[name], value, "{way} {name}");
        }
        assert!(asked["state"].len() > 20 && asked["code_challenge"].len() > 20);
        assert!(!format!("{asked:?}").contains(SECRET));

        // Whichever case the forge writes the address in.
        let script = account(forge, token, api, "Ada@Example.test", true);
        let script = scene.line.now(script);
        let query = format!("code=c0de&state={}", asked["state"]);
        let told = scene.back(way, &query, &cookie);
        assert_eq!(
            (told.status.as_u16(), told.location.as_deref()),
            (303, Some("/")),
            "{way}: {:?}",
            scene.logged()
        );
        let session = told.cookie.unwrap();
        assert!(session.starts_with("__Host-session="), "{way}");
        assert_eq!(scene.host.who(&session).as_deref(), Some("ada"));
        assert_eq!(scene.logged(), [""; 0]);

        script.finish().unwrap();
        let sent = script.sent();
        let form = String::from_utf8(sent[0].body.clone()).unwrap();
        assert!(form.contains(&format!("client_secret={SECRET}")), "{form}");
        assert!(form.contains("code_verifier="), "{form}");
        for request in &sent {
            assert_eq!(request.misdirected(), None);
            // Neither secret goes anywhere else, whatever the address says.
            let mut elsewhere = request.clone();
            elsewhere.url = SecretText::plain("https://evil.example/");
            assert!(elsewhere.misdirected().is_some(), "{way}");
        }

        // A sign-in is finished once.
        scene.line.now(ScriptedHttp::default());
        turned(&scene.back(way, &query, &cookie), "again");
    }
}

#[test]
fn an_address_not_verified_and_one_nobody_has_are_answered_alike() {
    let scene = Scene::new(&offering("[\"github\"]", GITHUB), ScriptedHttp::default());
    let unverified =
        "signing in with `github`: the provider says of no address that it is verified";
    let unnamed = "signing in with `github`: `[editor.people]` names nobody with the address";
    for (email, verified, said) in [
        // One that is Ada's, and not shown to be.
        ("ada@example.test", false, unverified),
        ("eve@example.test", false, unverified),
        ("eve@example.test", true, unnamed),
        // No letter but one of ASCII is another's in the other case.
        ("\u{212a}@example.test", true, unnamed),
    ] {
        let told = scene.forge("github", github(email, verified));
        turned(&told, "nobody");
        assert_eq!(scene.logged(), [said], "{email}");
    }

    let scene = Scene::oidc(&json!({}));
    let mut keys = Some(&[1][..]);
    for claims in [
        json!({ "email_verified": false }),
        json!({ "email_verified": null }),
        json!({ "email_verified": "yes" }),
        json!({ "email": null }),
        json!({ "email": "eve@example.test" }),
        // What somebody calls themselves is no address.
        json!({ "email": null, "name": "ada", "preferred_username": "ada@example.test" }),
    ] {
        let (told, _) = scene.openid(&claims, 1, keys.take());
        turned(&told, "nobody");
        assert_eq!(scene.logged().len(), 1, "{claims}");
    }
}

#[test]
fn an_address_an_id_token_leaves_out_is_asked_of_the_provider() {
    let endpoint = json!({ "userinfo_endpoint": format!("{ISSUER}/me") });
    let scene = Scene::oidc(&endpoint);
    let mut keys = Some(&[1][..]);
    let none = json!({ "email": null, "email_verified": null });
    let ada = json!({ "sub": "person-1", "email": "ada@example.test", "email_verified": true });
    let (told, script) = scene.openid_told(&none, 1, keys.take(), Some(&ada));
    assert_eq!(told.location.as_deref(), Some("/"), "{:?}", scene.logged());
    assert_eq!(
        scene.host.who(&told.cookie.unwrap()).as_deref(),
        Some("ada")
    );
    let asked = script.sent().pop().unwrap();
    assert_eq!(asked.misdirected(), None);

    // So is one whose ID token names the address and does not say that it is
    // verified.
    let named = json!({ "email": "ada@example.test", "email_verified": null });
    let (told, _) = scene.openid_told(&named, 1, None, Some(&ada));
    assert_eq!(told.location.as_deref(), Some("/"), "{:?}", scene.logged());

    // One whose ID token says it all is asked nothing more.
    let (told, _) = scene.openid(&json!({}), 1, None);
    assert_eq!(told.location.as_deref(), Some("/"));
    let (told, _) = scene.openid(&json!({ "email_verified": false }), 1, None);
    turned(&told, "nobody");
    scene.logged();

    // Nobody is who the endpoint does not say they are, or whose address is
    // verified by the one and named by the other.
    for (claims, info, why) in [
        (&none, json!({ "sub": "person-1" }), "nobody"),
        (
            &none,
            json!({ "sub": "person-1", "email": "ada@example.test", "email_verified": false }),
            "nobody",
        ),
        (
            &named,
            json!({ "sub": "person-1", "email": "eve@example.test", "email_verified": true }),
            "nobody",
        ),
        (
            &none,
            json!({ "sub": "person-2", "email": "ada@example.test", "email_verified": true }),
            "provider",
        ),
    ] {
        let (told, _) = scene.openid_told(claims, 1, None, Some(&info));
        turned(&told, why);
        assert_eq!(scene.logged().len(), 1, "{info}");
    }
}

#[test]
fn an_openid_provider_is_asked_as_it_says_of_itself() {
    for (more, basic, iss) in [
        (json!({}), true, true),
        (
            json!({
                "token_endpoint_auth_methods_supported": ["client_secret_post"],
                "authorization_response_iss_parameter_supported": true,
            }),
            false,
            false,
        ),
    ] {
        let scene = Scene::oidc(&more);
        let (told, script) = scene.openid(&json!({}), 1, Some(&[1]));
        assert_eq!(told.location.as_deref(), Some("/"), "{:?}", scene.logged());
        let ada = told.cookie.unwrap();
        assert_eq!(scene.host.who(&ada).as_deref(), Some("ada"));
        let asked = &script.sent()[0];
        let form = String::from_utf8(asked.body.clone()).unwrap();
        assert_eq!(form.contains("client_secret="), !basic);
        assert_eq!(asked.headers.get("authorization").is_some(), basic);

        // An answer that names no issuer passes only where none was promised.
        let (cookie, asked, endpoint) = scene.begin("oidc");
        assert_eq!(endpoint, format!("{ISSUER}/authorize"));
        assert_eq!(asked["scope"], "openid email");
        scene.line.now(ScriptedHttp::default().strays_answered());
        let told = scene.back("oidc", &format!("code=c&state={}", asked["state"]), &cookie);
        turned(&told, if iss { "provider" } else { "again" });
    }
}

#[test]
fn a_browser_that_did_not_begin_the_sign_in_does_not_finish_it() {
    let both = offering(
        "[\"github\", \"forgejo\"]",
        &format!("{GITHUB}[editor.forgejo]\nclient_id = \"reef-1\"\n"),
    );
    let scene = Scene::new(&both, ScriptedHttp::default());
    let (cookie, asked, _) = scene.begin("github");
    let state = &asked["state"];
    turned(
        &scene.back("github", &format!("code=c&state={state}"), ""),
        "again",
    );
    // Nor does the answer of another provider.
    let other = scene.back("forgejo", &format!("code=c&state={state}"), &cookie);
    turned(&other, "again");
    for query in ["code=c&state=another", "code=c", ""] {
        let (cookie, ..) = scene.begin("github");
        turned(&scene.back("github", query, &cookie), "again");
    }
    let (cookie, asked, _) = scene.begin("github");
    scene.ground.clock.advance(Duration::from_mins(11));
    let late = format!("code=c&state={}", asked["state"]);
    turned(&scene.back("github", &late, &cookie), "again");
    assert_eq!(scene.logged(), [""; 0]);
}

#[test]
fn a_client_that_begins_sign_ins_without_end_is_held_to_a_limit() {
    let scene = Scene::new(&offering("[\"github\"]", GITHUB), ScriptedHttp::default());
    for _ in 0..20 {
        scene.begin("github");
    }
    let more = || scene.host.ask("/auth/with/github", None, "");
    turned(&more(), "often");
    assert_eq!(scene.logged(), [""; 0]);
    scene.ground.clock.advance(Duration::from_secs(6));
    scene.begin("github");
    turned(&more(), "often");
}

#[test]
fn a_provider_that_refuses_or_fails_signs_nobody_in_and_the_log_says_why() {
    let scene = Scene::new(&offering("[\"github\"]", GITHUB), ScriptedHttp::default());
    let refused = |code: &str| {
        let (cookie, asked, _) = scene.begin("github");
        let query = format!("error={code}&state={}", asked["state"]);
        turned(&scene.back("github", &query, &cookie), "denied");
        scene.logged()
    };
    assert_eq!(refused("access_denied"), [""; 0]);
    assert_eq!(
        refused("redirect_uri_mismatch"),
        ["signing in with `github`: the provider refused: redirect_uri_mismatch"]
    );

    let token = "https://github.com/login/oauth/access_token";
    let wrong = json!({ "error": "incorrect_client_credentials" });
    let wrong = ScriptedHttp::default().answering(Method::Post, token, answer(200, &wrong));
    let grant = json!({ "access_token": TOKEN, "token_type": "bearer" });
    let unread = ScriptedHttp::default()
        .answering(Method::Post, token, answer(200, &grant))
        .answering(
            Method::Get,
            "https://api.github.com/user",
            answer(401, &json!({ "message": "Bad credentials" })),
        );
    let blank = json!({ "access_token": "a b\n", "token_type": "bearer" });
    let blank = ScriptedHttp::default().answering(Method::Post, token, answer(200, &blank));
    let silent = ScriptedHttp::default().unreached(Method::Post, token);
    for script in [wrong, unread, blank, silent] {
        turned(&scene.forge("github", script), "provider");
        let logged = scene.logged();
        assert_eq!(logged.len(), 1);
        assert!(logged[0].starts_with("signing in with `github`: "));
        for secret in [SECRET, TOKEN, "c0de"] {
            assert!(!logged[0].contains(secret), "{logged:?}");
        }
    }
}

#[test]
fn a_store_that_does_not_answer_sends_the_browser_back_to_the_editor() {
    let scene = Scene::new(&offering("[\"github\"]", GITHUB), ScriptedHttp::default());
    let down = || {
        scene
            .ground
            .kv
            .fail_next(StoreError::unavailable("it is down"));
    };
    // One read finds no session, and the next begins the sign-in.
    down();
    let told = scene.host.ask("/auth/with/github", None, "");
    turned(&told, "here");
    assert_eq!(scene.logged().len(), 1);
}

#[test]
fn a_key_the_provider_changed_is_asked_for_again_and_a_made_up_one_is_not() {
    let scene = Scene::oidc(&json!({}));
    let enter = |seed, keys| scene.openid(&json!({}), seed, keys).0;
    assert_eq!(enter(1, Some(&[1][..])).location.as_deref(), Some("/"));
    // The keys were just asked for, and are not again for a key they lack.
    turned(&enter(2, None), "provider");
    assert_eq!(scene.logged().len(), 1);
    scene.ground.clock.advance(Duration::from_secs(31));
    let entered = enter(2, Some(&[2])).cookie.unwrap();
    assert_eq!(scene.host.who(&entered).as_deref(), Some("ada"));
    // The one it took back signs nobody in from then on.
    scene.ground.clock.advance(Duration::from_secs(31));
    turned(&enter(1, Some(&[2])), "provider");
}

#[test]
fn an_id_token_of_another_sign_in_is_not_taken() {
    let scene = Scene::oidc(&json!({}));
    for claims in [
        json!({ "nonce": "another" }),
        json!({ "aud": "another" }),
        json!({ "iss": "https://evil.example" }),
        json!({ "exp": 1 }),
    ] {
        let (cookie, asked, _) = scene.begin("oidc");
        let token = id_token(&scene, &claims, &asked["nonce"], 1);
        let grant = json!({ "access_token": TOKEN, "token_type": "Bearer", "id_token": token });
        let keys: Value = serde_json::from_str(&published(&[1]).to_json()).unwrap();
        scene.line.now(
            ScriptedHttp::default()
                .answering(Method::Post, format!("{ISSUER}/token"), answer(200, &grant))
                .answering(Method::Get, format!("{ISSUER}/keys"), answer(200, &keys)),
        );
        let query = format!("code=c&state={}", asked["state"]);
        turned(&scene.back("oidc", &query, &cookie), "provider");
        assert_eq!(scene.logged().len(), 1, "{claims}");
    }
}

#[test]
fn a_provider_no_longer_offered_ends_its_sessions_and_no_other() {
    let ground = Ground::new();
    let both = offering("[\"magic-link\", \"invite\", \"github\"]", GITHUB);
    let scene = Scene::over(ground.clone(), &both, ScriptedHttp::default());
    let told = scene.forge("github", github("bo@example.test", true));
    let (at_github, by_mail) = (
        told.cookie.unwrap(),
        scene.host.sign_in(&ground, "bo@example.test"),
    );
    let who = |host: &Host| [&at_github, &by_mail].map(|cookie| host.who(cookie));
    let bo = Some("bo".to_owned());
    assert_eq!(who(&scene.host), [bo.clone(), bo.clone()]);
    assert_eq!(who(&ground.host(PEOPLE)), [None, bo.clone()]);
    let alone = offering("[\"github\"]", GITHUB);
    let alone = Scene::over(ground.clone(), &alone, ScriptedHttp::default());
    assert_eq!(who(&alone.host), [bo.clone(), None]);

    // A role is looked up as it is for whoever signed in by a link.
    let made = scene.host.invite(
        json!({ "name": "Eve", "locales": { "nl": ["reviewer"] } }),
        &at_github,
    );
    assert_ne!(made.1, "");
    let out = scene
        .host
        .ask("/auth/out/everywhere", Some(json!({})), &by_mail);
    assert_eq!(out.status, 204);
    assert_eq!(who(&scene.host), [None, None]);
}

#[test]
fn the_providers_are_told_by_the_names_they_go_by() {
    let more = format!("{GITHUB}{OIDC}name = \"Example\"\n");
    let toml = offering("[\"oidc\", \"invite\", \"github\"]", &more);
    let scene = Scene::new(&toml, described(&json!({})));
    let told = scene.host.ask("/auth/ways", None, "");
    assert_eq!(
        told.body,
        json!({
            "ways": ["oidc", "invite", "github"],
            "providers": { "github": "GitHub", "oidc": "Example" },
        })
    );
    // One that is not offered has no route.
    assert_eq!(scene.host.ask("/auth/with/gitlab", None, "").status, 404);
}

#[test]
fn a_sign_in_nobody_came_back_from_is_swept() {
    let toml = offering("[\"github\"]", GITHUB);
    let scene = Scene::new(&toml, ScriptedHttp::default());
    let ground = &scene.ground;
    scene.begin("github");
    let kept = || {
        let below = ["reef/app/auth".to_owned()];
        let page = ground.kv.page(&below, None, PageSize::new(10).unwrap());
        answered(page).unwrap().unwrap().keys.len()
    };
    let gate = reached(ground, &scene.line, &scene.log, &toml).unwrap();
    let app = App::new(Context(gate.csrf()));
    let app = gate.guard(app).unwrap();
    let sweep = || answered(app.fire(SWEEP_JOB, SystemTime::UNIX_EPOCH)).unwrap();
    sweep().unwrap();
    // The sign-in, and how many its client began.
    assert_eq!(kept(), 2);
    ground.clock.advance(Duration::from_hours(2));
    sweep().unwrap();
    assert_eq!(kept(), 0);
}

#[test]
fn a_provider_that_cannot_be_set_up_is_named_with_what_to_look_at() {
    let (ground, log) = (Ground::new(), Arc::default());
    let toml = offering("[\"oidc\"]", OIDC);
    let refused = |script: ScriptedHttp| {
        let line = Arc::new(Line::default());
        let script = line.now(script);
        let refused = reached(&ground, &line, &log, &toml).unwrap_err();
        script.finish().unwrap();
        assert!(matches!(refused, Unready::Provider(SignIn::Oidc, _)));
        let said = refused.to_string();
        assert!(!said.contains(SECRET), "{said}");
        let start = "nobody can sign in with `oidc`: ";
        said.strip_prefix(start).unwrap().to_owned()
    };
    let says = |why: &str| {
        format!("`{ISSUER}` does not say how: {why}; look at `issuer` in `[editor.oidc]`")
    };
    let of = |name: &str, value: Value| described(&json!({ name: value }));
    assert_eq!(
        refused(of("authorization_endpoint", Value::Null)),
        says("it names no authorization or no token endpoint")
    );
    assert_eq!(
        refused(of(
            "token_endpoint_auth_methods_supported",
            json!(["private_key_jwt"])
        )),
        says("it takes no client's secret")
    );
    let well_known = format!("{ISSUER}/.well-known/openid-configuration");
    for script in [
        of("issuer", json!("https://id.example/")),
        of("jwks_uri", Value::Null),
        ScriptedHttp::default().unreached(Method::Get, well_known),
    ] {
        let said = refused(script);
        assert!(said.starts_with(&format!("`{ISSUER}` does not say how: ")));
    }
    // An endpoint of this machine is one no secret is sent to in the clear.
    let plain = refused(of("token_endpoint", json!("http://localhost/token")));
    assert!(
        plain.starts_with("no secret is sent to its address: "),
        "{plain}"
    );
}

#[test]
fn a_provider_offered_is_one_the_host_reaches() {
    let config = config(&offering("[\"github\"]", GITHUB));
    let gate = || Gate::new(&config, Ground::new().ports()).unwrap();
    let said = "`auth` in `[editor]` offers `github`, and nothing says how to reach it";
    let unreached = answered(gate().reach(&config, BTreeMap::new(), Arc::new(|_| ())));
    assert_eq!(unreached.unwrap().unwrap_err().to_string(), said);
    let gate = gate();
    let app = App::new(Context(gate.csrf()));
    let refused = gate.guard(app).err().unwrap();
    assert_eq!(refused.to_string(), said);
    let shown = format!("{:?}", reaches(&Arc::default()));
    assert!(
        shown.contains("Reach") && !shown.contains(SECRET),
        "{shown}"
    );
}
