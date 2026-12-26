//! What a sign-in is put together from, and who it lets in after.

use std::sync::Arc;

use lunarlight_crypto::{Algorithm, CryptoError, SharedKey, Verifier, VerifyingKey};
use lunarlight_moth_auth::AuthRefusal;
use lunarlight_secret::Secret;
use lunarlight_store::StoreError;
use lunarlight_testkit::answered;
use lunarlight_token::Keys;
use reef_config::SignIn;
use serde_json::json;

use super::*;
use crate::testing::{Ground, PEOPLE, URL, config, over};

#[test]
fn a_way_that_is_not_built_is_refused_by_name() {
    for (name, way) in [
        ("github", SignIn::Github),
        ("gitlab", SignIn::Gitlab),
        ("forgejo", SignIn::Forgejo),
        ("oidc", SignIn::Oidc),
    ] {
        let config = config(&format!("[editor]\nauth = [\"invite\", \"{name}\"]\n"));
        let refused = Gate::new(&config, Ground::new().ports()).unwrap_err();
        assert_eq!(refused, Unready::Unbuilt(way));
        let said = format!(
            "signing in with `{name}` is not built yet; remove it from `auth` in `[editor]`"
        );
        assert_eq!(refused.to_string(), said);
    }
}

#[test]
fn a_url_that_is_no_origin_and_keys_that_read_no_link_are_refused() {
    for url in [
        "",
        "translate.example",
        "http://translate.example",
        "https://translate.example/app",
        "https://translate.example//",
        "https://translate.example?a",
        "https://translate.example#a",
        "https://ada@translate.example",
    ] {
        let ports = Ports {
            url: url.to_owned(),
            ..Ground::new().ports()
        };
        let refused = Gate::new(&config(""), ports).unwrap_err();
        assert!(matches!(refused, Unready::Setting(_)), "{url}");
        assert!(
            refused
                .to_string()
                .starts_with("the sign-in cannot be set up: ")
        );
    }
    let slashed = Ports {
        url: format!("{URL}/"),
        ..Ground::new().ports()
    };
    let gate = Gate::new(&config(""), slashed).unwrap();
    assert_eq!(gate.ports.url, URL);
    let ports = Ports {
        keys: Keys::new(),
        ..Ground::new().ports()
    };
    assert!(Gate::new(&config(""), ports).is_err());
}

#[test]
fn a_gate_shows_its_ways_and_no_key() {
    let gate = Gate::new(&config(PEOPLE), Ground::new().ports()).unwrap();
    let shown = format!("{gate:?}");
    assert!(shown.starts_with("Gate { ways: [MagicLink, Invite], ports: Ports { url: "));
    assert!(!shown.contains("k-1"), "{shown}");
}

#[test]
fn whoever_reef_toml_names_no_more_is_signed_in_no_more() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let (ada, bo) = (
        host.sign_in(&ground, "ada@example.test"),
        host.sign_in(&ground, "bo@example.test"),
    );
    let without = PEOPLE.replace(
        "[editor.people.ada]\nemail = \"ada@example.test\"\nroles = [\"admin\"]\n",
        "",
    );
    let later = ground.host(&without);
    assert_eq!(later.who(&ada), None);
    assert_eq!(
        later.ask("/auth/me", None, &ada).refused(),
        (401, "REEF-AUTH-1")
    );
    assert_eq!(later.who(&bo).as_deref(), Some("bo"));
}

#[test]
fn an_id_given_to_somebody_else_hands_them_no_session_and_leaves_none() {
    let ground = Ground::new();
    let ada = ground.host(PEOPLE).sign_in(&ground, "ada@example.test");
    let another = ground.host(&PEOPLE.replace("ada@example.test", "new@example.test"));
    assert_eq!(another.who(&ada), None);
    let new = another.sign_in(&ground, "new@example.test");
    assert_eq!(another.who(&new).as_deref(), Some("ada"));
}

#[test]
fn a_way_no_longer_offered_lets_in_nobody_it_let_in() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let ada = host.sign_in(&ground, "ada@example.test");
    let (_, token) = host.invite(json!({"name": "Eve", "roles": ["translator"]}), &ada);
    let entered = host.ask("/auth/invite/open", Some(json!({ "token": token })), "");
    let eve = entered.cookie.unwrap();
    assert!(host.who(&eve).is_some());

    let links = ground.host(&PEOPLE.replace(", \"invite\"", ""));
    assert_eq!(
        (links.who(&eve), links.who(&ada).as_deref()),
        (None, Some("ada"))
    );
}

#[test]
fn one_project_s_session_and_invite_are_no_other_s() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let ada = host.sign_in(&ground, "ada@example.test");
    let (_, token) = host.invite(json!({"name": "Eve", "roles": ["translator"]}), &ada);
    let ports = Ports {
        space: Space::new("other"),
        ..ground.ports()
    };
    let other = over(PEOPLE, ports);
    assert_eq!(other.who(&ada), None);
    let opened = other.ask("/auth/invite/open", Some(json!({ "token": token })), "");
    assert_eq!((opened.status.as_u16(), opened.cookie), (400, None));
}

/// A verifier that checks nothing, as one whose service is down.
struct Down;

impl Verifier for Down {
    fn verify(
        &self,
        _: Algorithm,
        _: VerifyingKey<'_>,
        _: &[u8],
        _: &[u8],
    ) -> impl Future<Output = Result<bool, CryptoError>> + Send {
        std::future::ready(Err(CryptoError::Refused { name: None }))
    }
}

#[test]
fn an_invite_whose_token_cannot_be_checked_is_the_host_s_fault() {
    let ground = Ground::new();
    let ada = ground.host(PEOPLE).sign_in(&ground, "ada@example.test");
    let (_, token) = ground
        .host(PEOPLE)
        .invite(json!({"name": "Eve", "roles": ["translator"]}), &ada);
    let ports = Ports {
        verifier: Arc::new(Down),
        ..ground.ports()
    };
    let down = over(PEOPLE, ports);
    let opened = down.ask("/auth/invite/open", Some(json!({ "token": token })), "");
    assert_eq!(opened.status, 500);
}

#[test]
fn a_key_replaced_reads_the_links_it_signed_while_it_is_kept() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let ada = host.sign_in(&ground, "ada@example.test");
    let (_, token) = host.invite(json!({"name": "Eve", "roles": ["translator"]}), &ada);
    let key = |byte| SharedKey::new(Secret::named("KEY", vec![byte; 32])).unwrap();
    let new = || Signing::hmac("k-2", key(9)).unwrap();
    let only = Keys::new().hmac("k-2", key(9)).unwrap();
    let both = only.clone().hmac("k-1", key(7)).unwrap();
    for (keys, status) in [(both, 200), (only, 400)] {
        let ports = Ports {
            signing: new(),
            keys,
            ..ground.ports()
        };
        let later = over(PEOPLE, ports);
        let checked = later.ask("/auth/invite/check", Some(json!({ "token": token })), "");
        assert_eq!(checked.status, status);
    }
}

#[test]
fn a_store_that_does_not_answer_lets_nobody_in_and_says_so() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let ada = host.sign_in(&ground, "ada@example.test");
    ground.kv.fail_next(StoreError::unavailable("it is down"));
    let me = host.ask("/auth/me", None, &ada);
    assert_eq!(me.status, 503);
    assert_eq!(host.who(&ada).as_deref(), Some("ada"));
}

#[test]
fn a_refusal_of_the_sign_in_s_own_is_kept_whole() {
    let refusal = AuthRefusal::Unrandom;
    assert_eq!(Unready::from(refusal.clone()), Unready::Setting(refusal));
}

#[test]
fn a_session_lasts_as_long_as_reef_toml_says_unused_and_in_all() {
    let ground = Ground::new();
    let set = PEOPLE.replace("[editor]\n", "[editor]\nidle_days = 2\nsession_days = 3\n");
    let host = ground.host(&set);
    let [used, left] = [0, 1].map(|_| host.sign_in(&ground, "ada@example.test"));
    let hours = |hours| ground.clock.advance(Duration::from_hours(hours));
    hours(47);
    assert!(host.who(&used).is_some());
    hours(2);
    assert_eq!((host.who(&used).is_some(), host.who(&left)), (true, None));
    hours(22);
    assert!(host.who(&used).is_some());
    hours(1);
    assert_eq!(host.who(&used), None);
}

#[test]
fn an_invite_gone_since_it_was_seen_is_revoked_as_none() {
    let gate = Gate::new(&config(PEOPLE), Ground::new().ports()).unwrap();
    let revoked = answered(gate.invites().revoke("invite-1", gate.now())).unwrap();
    assert_eq!(revoked.unwrap(), None);
    assert_eq!(answered(gate.invites().all()).unwrap().unwrap(), []);
}

#[test]
fn an_invite_stands_only_while_its_maker_could_make_it() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let [ada, bo] = ["ada", "bo"].map(|id| host.sign_in(&ground, &format!("{id}@example.test")));
    let wanted = json!({"name": "Eve", "locales": {"nl": ["reviewer"]}});
    let (id, token) = host.invite(wanted, &bo);
    let enter = |host: &crate::testing::Host| {
        host.ask("/auth/invite/open", Some(json!({ "token": token })), "")
    };
    let eve = enter(&host).cookie.unwrap();
    let stands = |host: &crate::testing::Host| {
        host.ask("/api/invites", None, &ada).body[0]["stands"].clone()
    };
    assert_eq!(
        (host.who(&eve), stands(&host)),
        (Some(id.clone()), json!(true))
    );

    let bo_s = "[editor.people.bo]\nemail = \"bo@example.test\"\nlocales = { nl = [\"admin\"] }\n";
    for change in [
        PEOPLE.replace(bo_s, ""),
        PEOPLE.replace("nl = [\"admin\"]", "nl = [\"reviewer\"]"),
        PEOPLE.replace("nl = [\"admin\"]", "de = [\"admin\"]"),
        PEOPLE.replace("bo@example.test", "new@example.test"),
    ] {
        assert_ne!(change, PEOPLE);
        let later = ground.host(&change);
        assert_eq!((later.who(&eve), stands(&later)), (None, json!(false)));
        let entered = enter(&later);
        assert_eq!((entered.status.as_u16(), entered.cookie), (400, None));
    }
    assert_eq!(ground.host(PEOPLE).who(&eve), Some(id));
}

#[test]
fn whoever_runs_the_server_invites_where_nobody_is_named() {
    let ground = Ground::new();
    let gate = Gate::new(&config(""), ground.ports()).unwrap();
    let wanted = |roles: &[&str]| crate::Wanted {
        name: "Eve".to_owned(),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        locales: [].into(),
        days: crate::Wanted::DAYS,
    };
    let (invite, link) = answered(gate.host_invites(wanted(&["admin"])))
        .unwrap()
        .unwrap();
    assert_eq!((invite.by.as_str(), invite.name.as_str()), ("host", "Eve"));
    let token = link
        .expose()
        .strip_prefix(&format!("{URL}/invite#"))
        .unwrap();
    let host = ground.host("");
    let entered = host.ask("/auth/invite/open", Some(json!({ "token": token })), "");
    let eve = entered.cookie.unwrap();
    assert_eq!(host.who(&eve).as_ref(), Some(&invite.id));

    let listed = || answered(gate.host_lists()).unwrap().unwrap();
    assert_eq!(listed(), [(invite.clone(), true)]);
    let revoked = answered(gate.host_revokes(&invite.id)).unwrap().unwrap();
    assert_eq!(listed(), [(revoked, false)]);
    assert_eq!(host.who(&eve), None);

    let none = answered(gate.host_invites(wanted(&[])))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        none.to_string(),
        "REEF-AUTH-4: An invite gives a role wherever it opens."
    );
    let unknown = answered(gate.host_revokes("invite-1"))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        unknown.to_string(),
        "REEF-AUTH-5: The project has no such invite."
    );
    let refused = crate::Refused::from(AuthRefusal::Unrandom);
    assert_eq!(refused.to_string(), AuthRefusal::Unrandom.to_string());
}
