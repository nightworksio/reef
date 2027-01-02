use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use lunarlight_crypto::{
    Algorithm, Material, PrivateKey, SigningKey, decode_base64url, encode_base64url,
};
use lunarlight_crypto_rustcrypto::RustCrypto;
use lunarlight_rand::Undrawn;
use lunarlight_secret::Secret;
use lunarlight_store::{Current, Kv, Pair, Stamped, StoreError, Versionstamp};
use lunarlight_testkit::{FakeKv, answered};
use serde_json::{Value, json};

use super::*;
use crate::testing::{Ground, Host, PEOPLE, Told, URL};

const MANY: &str = "\"magic-link\", \"passkey\", \"invite\"";

/// The project of the tests, whose `auth` is `ways`.
fn people(ways: &str) -> String {
    PEOPLE.replace("\"magic-link\", \"invite\"", ways)
}

/// What holds a passkey: a key of its own, which signs as a browser has it.
struct Device {
    key: PrivateKey,
    credential: Vec<u8>,
    /// Whom it was made for, as the editor named them.
    handle: RefCell<Value>,
    /// Whether it says that the passkey is on other devices too.
    synced: bool,
    origin: &'static str,
}

/// A byte string of CBOR.
fn bytes(of: &[u8]) -> Vec<u8> {
    let length = u8::try_from(of.len()).unwrap();
    [&[0x58, length], of].concat()
}

impl Device {
    fn new(seed: u8) -> Self {
        let prefix = [
            0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22,
            0x04, 0x20,
        ];
        let der = [&prefix[..], &[seed; 32]].concat();
        Self {
            key: PrivateKey::from_pkcs8(Secret::new(der)).unwrap(),
            credential: vec![seed; 32],
            handle: RefCell::default(),
            synced: false,
            origin: URL,
        }
    }

    /// The data of the authenticator: the editor's domain, that somebody was
    /// there and was verified, and how often it signed.
    fn data(&self, more: u8) -> Vec<u8> {
        let synced = if self.synced { 0x18 } else { 0 };
        let domain = Digest::of("translate.example");
        let flags = [0x05 | more | synced, 0, 0, 0, 0];
        [domain.as_bytes(), &flags[..]].concat()
    }

    fn client(&self, kind: &str, options: &Value) -> Vec<u8> {
        let client = json!({
            "type": kind, "challenge": options["challenge"], "origin": self.origin,
            "crossOrigin": false,
        });
        client.to_string().into_bytes()
    }

    /// What the browser answers `options` with where a passkey is made.
    fn makes(&self, options: &Value) -> Value {
        *self.handle.borrow_mut() = options["user"]["id"].clone();
        let public = RustCrypto::new(Undrawn).public_half(&self.key).unwrap();
        let Material::Ed25519(point) = public.material() else {
            panic!("it is no such key");
        };
        // {1: 1, 3: -8, -1: 6, -2: the point}, as an authenticator writes one.
        let held = [
            &[0xa4, 0x01, 0x01, 0x03, 0x27, 0x20, 0x06, 0x21][..],
            &bytes(point),
        ]
        .concat();
        let length = u16::try_from(self.credential.len()).unwrap().to_be_bytes();
        let data = [
            &self.data(0x40)[..],
            &[0; 16],
            &length,
            &self.credential,
            &held,
        ]
        .concat();
        let attested = [
            &[0xa3, 0x63][..],
            b"fmt",
            &[0x64],
            b"none",
            &[0x67],
            b"attStmt",
            &[0xa0, 0x68],
            b"authData",
            &bytes(&data),
        ];
        let id = encode_base64url(&self.credential);
        json!({
            "id": id, "rawId": id, "type": "public-key",
            "response": {
                "clientDataJSON": encode_base64url(&self.client("webauthn.create", options)),
                "attestationObject": encode_base64url(&attested.concat()),
            },
        })
    }

    /// What the browser answers `options` with where a passkey signs in.
    fn signs(&self, options: &Value) -> Value {
        let (data, client) = (self.data(0), self.client("webauthn.get", options));
        let signed = [&data[..], Digest::of(&client).as_bytes()].concat();
        let crypto = RustCrypto::new(Undrawn);
        let signature = crypto.signed(Algorithm::Ed25519, SigningKey::Private(&self.key), &signed);
        let id = encode_base64url(&self.credential);
        json!({
            "id": id, "rawId": id, "type": "public-key",
            "response": {
                "clientDataJSON": encode_base64url(&client),
                "authenticatorData": encode_base64url(&data),
                "signature": encode_base64url(&signature.unwrap()),
                "userHandle": *self.handle.borrow(),
            },
        })
    }
}

/// `device`'s passkey added as `name` by whoever `cookie` is of.
fn adds(host: &Host, device: &Device, name: &str, cookie: &str) -> Told {
    let begun = host.ask("/api/passkeys", Some(json!({ "name": "Key" })), cookie);
    assert_eq!(begun.status, 200, "{}", begun.body);
    let both = format!("{cookie}; {}", begun.cookie.unwrap());
    let made = json!({ "name": name, "response": device.makes(&begun.body) });
    host.ask("/api/passkeys/keep", Some(made), &both)
}

/// Whoever signs in by `device`'s passkey.
fn enters(host: &Host, device: &Device) -> Told {
    let begun = host.ask("/auth/passkey", Some(json!({})), "");
    assert_eq!(begun.status, 200, "{}", begun.body);
    let ceremony = begun.cookie.unwrap();
    host.ask(
        "/auth/passkey/open",
        Some(device.signs(&begun.body)),
        &ceremony,
    )
}

fn listed(host: &Host, cookie: &str) -> Value {
    host.ask("/api/passkeys", None, cookie).body
}

#[test]
fn a_passkey_signs_in_whoever_added_it_and_nobody_else() {
    let ground = Ground::new();
    let host = ground.host(&people(MANY));
    let ada = host.sign_in(&ground, "ada@example.test");
    let me = host.ask("/auth/me", None, &ada);
    assert_eq!(me.body["passkeys"], true);
    assert_eq!(listed(&host, &ada), json!([]));
    let mut laptop = Device::new(1);
    laptop.synced = true;
    let added = adds(&host, &laptop, " My laptop ", &ada);
    assert_eq!(added.status, 201, "{}", added.body);
    let now = 1_798_279_200;
    assert_eq!(added.body["name"], "My laptop");
    assert_eq!(added.body["added"], now);
    assert_eq!(added.body["synced"], true);
    assert_eq!(added.body.get("used"), None);
    assert_eq!(listed(&host, &ada), json!([added.body]));

    // Nobody is asked who they are: the passkey says it.
    ground.clock.advance(Duration::from_hours(1));
    let entered = enters(&host, &laptop);
    assert_eq!(entered.status, 204, "{}", entered.body);
    let session = entered.cookie.unwrap();
    assert_eq!(host.who(&session).as_deref(), Some("ada"));
    assert_eq!(listed(&host, &session)[0]["used"], now + 3600);
    // It is hers alone, in any session of hers.
    let bo = host.sign_in(&ground, "bo@example.test");
    assert_eq!(listed(&host, &bo), json!([]));
    assert_eq!(listed(&host, &ada)[0]["name"], "My laptop");
    // One nobody added signs nobody in, and is told as little as another.
    let strange = enters(&host, &Device::new(2));
    assert_eq!(strange.status, 401);
    assert_eq!(strange.cookie, None);
}

#[test]
fn an_answer_for_another_site_or_to_another_challenge_signs_nobody_in() {
    let ground = Ground::new();
    let host = ground.host(&people(MANY));
    let ada = host.sign_in(&ground, "ada@example.test");
    let mut device = Device::new(1);
    assert_eq!(adds(&host, &device, "Key", &ada).status, 201);
    let begun = host.ask("/auth/passkey", Some(json!({})), "");
    let (ceremony, answer) = (begun.cookie.unwrap(), device.signs(&begun.body));
    // Sent from a page of another site, it is not read.
    let other = host.from(
        "https://another.example",
        "/auth/passkey/open",
        Some(answer.clone()),
        &ceremony,
    );
    assert_eq!(other.status, 403);
    // Without the cookie of who asked, it answers nothing.
    let alone = host.ask("/auth/passkey/open", Some(answer.clone()), "");
    assert_eq!(alone.status, 400);
    let open = |answer: &Value| host.ask("/auth/passkey/open", Some(answer.clone()), &ceremony);
    assert_eq!(open(&answer).status, 204);
    // And it is answered once.
    assert_eq!(open(&answer).status, 400);
    device.origin = "https://another.example";
    assert_eq!(enters(&host, &device).status, 401);
    let none = host.ask("/auth/passkey/open", Some(json!({})), &ceremony);
    assert!(none.status.is_client_error());
}

#[test]
fn a_passkey_is_added_soon_after_a_sign_in_and_by_nobody_else() {
    let ground = Ground::new();
    let host = ground.host(&people(MANY));
    for path in [
        "/api/passkeys",
        "/api/passkeys/keep",
        "/api/passkeys/remove",
    ] {
        let asked = match path {
            "/api/passkeys/keep" => json!({ "name": "a", "response": {} }),
            "/api/passkeys/remove" => json!({ "id": "a" }),
            _ => json!({ "name": "a" }),
        };
        assert_eq!(host.ask(path, Some(asked), "").status, 401, "{path}");
    }
    assert_eq!(host.ask("/api/passkeys", None, "").status, 401);
    let ada = host.sign_in(&ground, "ada@example.test");
    let device = Device::new(1);
    let begun = host.ask("/api/passkeys", Some(json!({ "name": "Key" })), &ada);
    // What the browser is told of her is what the editor shows, and a handle
    // that names nobody.
    assert_eq!(begun.body["user"]["name"], "ada");
    assert!(!begun.body.to_string().contains("example.test"));
    let handle = begun.body["user"]["id"].as_str().unwrap();
    let handle = String::from_utf8(decode_base64url(handle).unwrap()).unwrap();
    assert!(!handle.contains("ada"), "{handle}");

    for name in ["", "  ", &"x".repeat(101), "a\nb"] {
        // Said before the browser makes one that nothing keeps.
        let told = host.ask("/api/passkeys", Some(json!({ "name": name })), &ada);
        assert_eq!(told.refused(), (422, "REEF-AUTH-10"), "{name:?}");
        let told = adds(&host, &device, name, &ada);
        assert_eq!(told.refused(), (422, "REEF-AUTH-10"), "{name:?}");
    }
    let longest = "é".repeat(100);
    assert_eq!(adds(&host, &Device::new(9), &longest, &ada).status, 201);
    // Somebody else, signed in to the same browser meanwhile, is not added it.
    let bo = host.sign_in(&ground, "bo@example.test");
    let both = format!("{bo}; {}", begun.cookie.unwrap());
    let made = json!({ "name": "a", "response": device.makes(&begun.body) });
    assert_eq!(
        host.ask("/api/passkeys/keep", Some(made), &both).status,
        400
    );
    assert_eq!(listed(&host, &bo), json!([]));

    ground.clock.advance(Duration::from_mins(11));
    let late = host.ask("/api/passkeys", Some(json!({ "name": "Key" })), &ada);
    assert_eq!(late.refused(), (401, "REEF-AUTH-7"));
}

#[test]
fn a_passkey_taken_away_ends_what_passkeys_began() {
    let ground = Ground::new();
    let host = ground.host(&people(MANY));
    let ada = host.sign_in(&ground, "ada@example.test");
    let (laptop, phone) = (Device::new(1), Device::new(2));
    assert_eq!(adds(&host, &laptop, "Laptop", &ada).status, 201);
    ground.clock.advance(Duration::from_secs(1));
    assert_eq!(adds(&host, &phone, "Phone", &ada).status, 201);
    // The same is not added twice.
    assert!(adds(&host, &phone, "Again", &ada).status.is_client_error());
    let theirs = listed(&host, &ada);
    assert_eq!(theirs[0]["name"], "Phone");
    let session = enters(&host, &phone).cookie.unwrap();
    let remove = |id: &Value, cookie: &str| {
        host.ask("/api/passkeys/remove", Some(json!({ "id": id })), cookie)
    };
    let bo = host.sign_in(&ground, "bo@example.test");
    assert_eq!(
        remove(&theirs[0]["id"], &bo).refused(),
        (404, "REEF-AUTH-9")
    );
    assert_eq!(remove(&json!("none"), &ada).refused(), (404, "REEF-AUTH-9"));
    assert_eq!(host.who(&session).as_deref(), Some("ada"));
    assert_eq!(remove(&theirs[0]["id"], &ada).status, 204);
    assert_eq!(host.who(&session), None);
    assert_eq!(host.who(&ada).as_deref(), Some("ada"));
    assert_eq!(enters(&host, &phone).status, 401);
    // The other signs in as before.
    let session = enters(&host, &laptop).cookie.unwrap();
    assert_eq!(host.who(&session).as_deref(), Some("ada"));
    // Signing out everywhere ends that one too, and takes no passkey away.
    assert_eq!(
        host.ask("/auth/out/everywhere", Some(json!({})), &ada)
            .status,
        204
    );
    assert_eq!(host.who(&session), None);
    assert_eq!(enters(&host, &laptop).status, 204);
}

#[test]
fn a_key_made_where_a_passkey_signed_in_ends_as_one_is_taken_away() {
    let ground = Ground::new();
    let host = ground.host(&format!("{}[mcp]\nhttp = true\n", people(MANY)));
    let ada = host.sign_in(&ground, "ada@example.test");
    let device = Device::new(1);
    let added = adds(&host, &device, "Key", &ada);
    let session = enters(&host, &device).cookie.unwrap();
    for (name, cookie) in [("by link", &ada), ("by passkey", &session)] {
        let wanted = json!({ "name": name, "uses": [] });
        assert_eq!(host.ask("/api/keys", Some(wanted), cookie).status, 201);
    }
    let standing = || {
        let keys = host.ask("/api/keys", None, &ada).body;
        let keys = keys.as_array().unwrap().clone();
        let standing = keys.iter().filter(|key| key["stands"] == true);
        let names = standing.map(|key| key["name"].as_str().unwrap().to_owned());
        names.collect::<BTreeSet<_>>()
    };
    let both = ["by link", "by passkey"].map(str::to_owned);
    assert_eq!(standing(), BTreeSet::from(both));
    let named = json!({ "id": added.body["id"] });
    assert_eq!(
        host.ask("/api/passkeys/remove", Some(named), &ada).status,
        204
    );
    assert_eq!(standing(), BTreeSet::from(["by link".to_owned()]));
}

#[test]
fn a_passkey_opens_no_more_than_its_person_does_now() {
    let ground = Ground::new();
    let (ada_s, di_s) = (Device::new(1), Device::new(2));
    let host = ground.host(&people(MANY));
    let ada = host.sign_in(&ground, "ada@example.test");
    assert_eq!(adds(&host, &ada_s, "Key", &ada).status, 201);
    // Somebody invited adds one as well, which their invite holds.
    let wanted = json!({ "name": "Eve", "roles": ["translator"], "days": 2 });
    let (id, token) = host.invite(wanted, &ada);
    let eve = host.ask("/auth/invite/open", Some(json!({ "token": token })), "");
    let eve = eve.cookie.unwrap();
    let begun = host.ask("/api/passkeys", Some(json!({ "name": "Key" })), &eve);
    assert_eq!(begun.body["user"]["displayName"], "Eve");
    assert_eq!(adds(&host, &di_s, "Key", &eve).status, 201);
    let session = enters(&host, &di_s).cookie.unwrap();
    assert_eq!(host.who(&session), Some(id.clone()));
    assert_eq!(
        host.ask("/api/invites/revoke", Some(json!({ "id": id })), &ada)
            .status,
        200
    );
    assert_eq!(host.who(&session), None);
    assert_eq!(enters(&host, &di_s).refused(), (401, "REEF-AUTH-1"));

    // Once the project offers them no more, none signs in, and what one began
    // has ended.
    let session = enters(&host, &ada_s).cookie.unwrap();
    let without = ground.host(PEOPLE);
    assert_eq!(without.who(&session), None);
    assert_eq!(without.who(&ada).as_deref(), Some("ada"));
    let me = without.ask("/auth/me", None, &ada);
    assert_eq!(me.body.get("passkeys"), None);
    assert_eq!(
        without.ask("/auth/passkey", Some(json!({})), "").status,
        404
    );
    // Nor whom an invite let in, where no invite does.
    let uninvited = ground.host(&people("\"magic-link\", \"passkey\""));
    assert_eq!(uninvited.who(&session).as_deref(), Some("ada"));
    assert_eq!(uninvited.who(&eve), None);
}

#[test]
fn one_person_has_so_many_passkeys_and_no_more() {
    let ground = Ground::new();
    let host = ground.host(&people(MANY));
    let ada = host.sign_in(&ground, "ada@example.test");
    for seed in 1..=20 {
        assert_eq!(adds(&host, &Device::new(seed), "Key", &ada).status, 201);
    }
    let more = host.ask("/api/passkeys", Some(json!({ "name": "Key" })), &ada);
    assert_eq!(more.refused(), (422, "REEF-AUTH-10"));
}

#[test]
fn several_begun_at_once_are_no_way_past_it() {
    let ground = Ground::new();
    let host = ground.host(&people(MANY));
    let ada = host.sign_in(&ground, "ada@example.test");
    for seed in 1..=19 {
        assert_eq!(adds(&host, &Device::new(seed), "Key", &ada).status, 201);
    }
    let begun = [20, 21].map(|seed| {
        (
            Device::new(seed),
            host.ask("/api/passkeys", Some(json!({ "name": "Key" })), &ada),
        )
    });
    let kept = begun.map(|(device, begun)| {
        let both = format!("{ada}; {}", begun.cookie.unwrap());
        let made = json!({ "name": "Key", "response": device.makes(&begun.body) });
        host.ask("/api/passkeys/keep", Some(made), &both)
            .status
            .as_u16()
    });
    assert_eq!(kept, [201, 422]);
}

#[test]
fn a_client_that_begins_sign_ins_without_end_is_held_to_a_limit() {
    let ground = Ground::new();
    let host = ground.host(&people(MANY));
    let begin = || {
        host.ask("/auth/passkey", Some(json!({})), "")
            .status
            .as_u16()
    };
    for _ in 0..20 {
        assert_eq!(begin(), 200);
    }
    assert_eq!(begin(), 429);
    ground.clock.advance(Duration::from_secs(6));
    assert_eq!([begin(), begin()], [200, 429]);
}

/// A store that fails one call, once so many were answered.
struct Fails {
    kv: Arc<FakeKv>,
    left: AtomicUsize,
}

impl Fails {
    fn counted(&self) -> Result<(), StoreError> {
        match self.left.fetch_sub(1, Ordering::Relaxed) {
            0 => Err(StoreError::unavailable("no answer")),
            _ => Ok(()),
        }
    }
}

impl Current for Fails {}

impl Kv for Fails {
    async fn get(&self, key: &[String]) -> Result<Option<Stamped>, StoreError> {
        self.counted()?;
        self.kv.get(key).await
    }

    async fn set_if(
        &self,
        key: &[String],
        value: Vec<u8>,
        expected: Option<Versionstamp>,
    ) -> Result<Option<Versionstamp>, StoreError> {
        self.counted()?;
        self.kv.set_if(key, value, expected).await
    }

    async fn delete_if(&self, key: &[String], expected: Versionstamp) -> Result<bool, StoreError> {
        self.counted()?;
        self.kv.delete_if(key, expected).await
    }

    async fn list(&self, prefix: &[String]) -> Result<Vec<Pair>, StoreError> {
        self.counted()?;
        self.kv.list(prefix).await
    }
}

#[test]
fn a_removal_that_a_store_stopped_is_finished_by_asking_again() {
    for answered in 0.. {
        let ground = Ground::new();
        let host = ground.host(&people(MANY));
        let ada = host.sign_in(&ground, "ada@example.test");
        let device = Device::new(1);
        let added = adds(&host, &device, "Key", &ada);
        let session = enters(&host, &device).cookie.unwrap();
        let remove = |host: &Host| {
            let named = json!({ "id": added.body["id"] });
            host.ask("/api/passkeys/remove", Some(named), &ada)
                .status
                .as_u16()
        };
        let mut ports = ground.ports();
        ports.kv = Arc::new(CurrentKv::new(Arc::new(Fails {
            kv: Arc::clone(&ground.kv),
            left: AtomicUsize::new(answered),
        })));
        let first = remove(&crate::testing::over(&people(MANY), ports));
        // Wherever it stopped, asking again leaves nobody signed in by it.
        let again = remove(&host);
        assert_eq!(host.who(&session), None, "after {answered}");
        assert_eq!(enters(&host, &device).status, 401, "after {answered}");
        if first == 204 {
            assert!(answered > 4, "it was never stopped");
            break;
        }
        assert!([204, 404].contains(&again), "after {answered}: {again}");
    }
}

#[test]
fn a_store_that_is_away_signs_nobody_in() {
    let ground = Ground::new();
    let host = ground.host(&people(MANY));
    let ada = host.sign_in(&ground, "ada@example.test");
    let device = Device::new(1);
    assert_eq!(adds(&host, &device, "Key", &ada).status, 201);
    let begun = host.ask("/auth/passkey", Some(json!({})), "");
    ground.kv.fail_next(StoreError::unavailable("no answer"));
    let answer = device.signs(&begun.body);
    let told = host.ask("/auth/passkey/open", Some(answer), &begun.cookie.unwrap());
    assert_eq!(told.refused(), (503, "REEF-AUTH-6"));
    // What is kept and does not read signs nobody in, and is listed.
    let kept = Kept {
        subject: "ada".to_owned(),
        name: "Key".to_owned(),
        added: Timestamp::UNIX_EPOCH,
        used: None,
        record: "{".to_owned(),
    };
    assert!(record(&kept).is_err());
    assert!(!super::listed("a".to_owned(), &kept).synced);
    let of = Kept::from_bytes(&kept.to_bytes().unwrap()).unwrap();
    assert_eq!(of, kept);
    assert!(Kept::from_bytes(b"{}").is_err());
}

#[test]
fn an_editor_at_no_domain_has_no_passkeys() {
    let mut ports = Ground::new().ports();
    ports.url = "http://127.0.0.1:8080".to_owned();
    let refused = Passkeyed::new(&ports, "reef").map(|_| ()).unwrap_err();
    assert_eq!(refused, SignInRefusal::Setting { what: PARTY });
    ports.url = "http://localhost:8080".to_owned();
    assert!(Passkeyed::new(&ports, "reef").is_ok());
}

#[test]
fn what_a_passkey_signed_in_with_is_kept_unless_it_changed_since() {
    let kept = |record: &str, used| Kept {
        subject: "ada".to_owned(),
        name: "Key".to_owned(),
        added: Timestamp::UNIX_EPOCH,
        used,
        record: record.to_owned(),
    };
    let now: Timestamp = crate::testing::NOW.parse().unwrap();
    let before = kept("5", None);
    assert_eq!(
        used(Some(before.clone()), "5", "6", now),
        Change::Keep(kept("6", Some(now)))
    );
    assert_eq!(used(Some(kept("7", None)), "5", "6", now), Change::Leave);
    assert_eq!(used(None, "5", "6", now), Change::Leave);
}

#[test]
fn a_host_that_names_no_client_holds_nobody_to_the_limit() {
    let ground = Ground::new();
    let config = crate::testing::config(&people(MANY));
    let gate = Gate::new(&config, ground.ports()).unwrap();
    for _ in 0..25 {
        assert!(answered(gate.challenged(None)).unwrap().is_ok());
    }
}

#[test]
fn a_gate_that_offers_no_passkeys_begins_no_sign_in_by_one() {
    let config = crate::testing::config(PEOPLE);
    let gate = Gate::new(&config, Ground::new().ports()).unwrap();
    let refused = answered(gate.challenged(None)).unwrap().unwrap_err();
    let Refused::Problem(problem) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(problem, problem::unoffered("passkey"));
}
