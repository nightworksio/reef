//! What the editor is answered, over the whole application.

use std::time::Duration;

use lunarlight_moth::TestHost;
use lunarlight_store::{Kv as _, StoreError};
use lunarlight_testkit::answered;
use reef_config::Member;
use reef_store::{Kind, Space};
use serde_json::{Value, json};

use super::*;
use crate::Ports;
use crate::testing::{Context, Ground, Host, NOW, PEOPLE, URL, over};

const DAY: Duration = Duration::from_hours(24);

fn token(token: &str) -> Value {
    json!({ "token": token })
}

/// A project whose Ada is signed in.
fn ada() -> (Ground, Host, String) {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let ada = host.sign_in(&ground, "ada@example.test");
    (ground, host, ada)
}

#[test]
fn the_ways_are_told_to_anybody() {
    let ground = Ground::new();
    let told = ground.host(PEOPLE).ask("/auth/ways", None, "");
    assert_eq!(
        told.body,
        json!({"ways": ["magic-link", "invite"], "providers": {}})
    );
    let told = ground.host("").ask("/auth/ways", None, "");
    assert_eq!(told.body, json!({"ways": ["invite"], "providers": {}}));
}

#[test]
fn a_sign_in_link_is_mailed_to_whom_reef_toml_names_and_told_of_nobody() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    let ask = |email: &str| host.ask("/auth/link", Some(json!({ "email": email })), "");
    let (known, unknown) = (ask(" Ada@Example.test "), ask("eve@example.test"));
    assert_eq!(
        (known.status, &known.body),
        (StatusCode::ACCEPTED, &Value::Null)
    );
    assert_eq!((unknown.status, unknown.body), (known.status, known.body));
    assert_eq!(ground.mailed.to(), ["ada@example.test"]);
    assert_eq!(ask("").status, 422);
}

#[test]
fn a_sign_in_link_says_whom_it_is_of_and_opens_once() {
    let ground = Ground::new();
    let host = ground.host(PEOPLE);
    host.ask("/auth/link", Some(json!({"email": "bo@example.test"})), "");
    let link = ground.mailed.token();
    for _ in 0..2 {
        let checked = host.ask("/auth/link/check", Some(token(&link)), "");
        assert_eq!(
            checked.body,
            json!({"id": "bo", "roles": [], "locales": {"nl": ["admin"]}})
        );
        assert_eq!(checked.cookie, None);
    }
    let opened = host.ask("/auth/link/open", Some(token(&link)), "");
    assert_eq!(
        (opened.status, &opened.body),
        (StatusCode::NO_CONTENT, &Value::Null)
    );
    let me = host.ask("/auth/me", None, &opened.cookie.unwrap());
    let gives = json!({
        "roles": [], "locales": {"nl": ["admin", "reviewer", "translator"]}, "days": 30,
        "most": 365,
    });
    assert_eq!(
        me.body,
        json!({"id": "bo", "roles": [], "locales": {"nl": ["admin"]}, "invites": gives})
    );
    for path in ["/auth/link/open", "/auth/link/check"] {
        let again = host.ask(path, Some(token(&link)), "");
        assert_eq!((again.status.as_u16(), again.cookie), (400, None));
    }
}

#[test]
fn a_link_of_somebody_since_removed_signs_nobody_in() {
    let ground = Ground::new();
    let ask = Some(json!({"email": "ada@example.test"}));
    ground.host(PEOPLE).ask("/auth/link", ask, "");
    let later = ground.host(&PEOPLE.replace("ada@example.test", "new@example.test"));
    let opened = later.ask("/auth/link/open", Some(token(&ground.mailed.token())), "");
    assert_eq!((opened.status.as_u16(), opened.cookie), (400, None));
}

#[test]
fn an_invite_lets_its_person_in_with_its_roles_until_its_time_is_up() {
    let (ground, host, ada) = ada();
    let wanted = json!({"name": " Eve ", "locales": {"nl": ["translator"]}, "days": 2});
    let (id, link) = host.invite(wanted, &ada);
    assert_eq!((id.len(), id.starts_with(Member::INVITED)), (27, true));
    let checked = host.ask("/auth/invite/check", Some(token(&link)), "");
    let until = "2026-12-28T10:00:00Z";
    assert_eq!(
        checked.body,
        json!({"name": "Eve", "roles": [], "locales": {"nl": ["translator"]}, "until": until})
    );
    let enter = || host.ask("/auth/invite/open", Some(token(&link)), "");
    let (first, second) = (enter().cookie.unwrap(), enter().cookie.unwrap());
    assert_ne!(first, second);
    let me = host.ask("/auth/me", None, &second);
    assert_eq!(
        me.body,
        json!({"id": id, "name": "Eve", "roles": [], "locales": {"nl": ["translator"]}})
    );

    ground.clock.advance(Duration::from_hours(47));
    assert_eq!(host.who(&first).as_ref(), Some(&id));
    ground.clock.advance(Duration::from_secs(3599));
    assert_eq!(host.who(&first), Some(id));
    ground.clock.advance(Duration::from_secs(1));
    assert_eq!(host.who(&first), None);
    let late = enter();
    assert_eq!((late.status.as_u16(), late.cookie), (400, None));
}

#[test]
fn an_invite_stands_thirty_days_unless_its_maker_says() {
    let (_, host, ada) = ada();
    host.invite(json!({"name": "Eve", "roles": ["translator"]}), &ada);
    let listed = host.ask("/api/invites", None, &ada);
    let id = listed.body[0]["id"].clone();
    assert_eq!(
        listed.body,
        json!([{
            "id": id, "name": "Eve", "roles": ["translator"], "locales": {}, "by": "ada",
            "at": NOW, "until": "2027-01-25T10:00:00Z", "revoked": null, "stands": true,
            "host": false,
        }])
    );
}

#[test]
fn an_invite_revoked_ends_what_it_opened_and_keeps_when() {
    let (ground, host, ada) = ada();
    let (id, link) = host.invite(json!({"name": "Eve", "roles": ["reviewer"]}), &ada);
    let eve = host
        .ask("/auth/invite/open", Some(token(&link)), "")
        .cookie
        .unwrap();
    let revoke = || host.ask("/api/invites/revoke", Some(json!({ "id": id })), &ada);
    ground.clock.advance(DAY);
    let at = "2026-12-27T10:00:00Z";
    assert_eq!(revoke().body["revoked"], json!(at));
    ground.clock.advance(DAY);
    assert_eq!(revoke().body["revoked"], json!(at));
    assert_eq!(host.who(&eve), None);
    for path in ["/auth/invite/check", "/auth/invite/open"] {
        let shut = host.ask(path, Some(token(&link)), "");
        assert_eq!((shut.status.as_u16(), shut.cookie), (400, None));
    }
}

#[test]
fn an_invite_is_made_by_an_admin_of_every_language_it_opens() {
    let (ground, host, ada) = ada();
    let [bo, cy, di] =
        ["bo", "cy", "di"].map(|id| host.sign_in(&ground, &format!("{id}@example.test")));
    let of = |roles: Value, locales: Value| {
        Some(json!({"name": "Eve", "roles": roles, "locales": locales}))
    };
    let everywhere = of(json!(["translator"]), json!({}));
    let dutch = of(json!([]), json!({"nl": ["reviewer"]}));
    let german = of(json!([]), json!({"de": ["translator"]}));
    let both = of(
        json!([]),
        json!({"nl": ["translator"], "de": ["translator"]}),
    );
    let mixed = of(json!(["translator"]), json!({"nl": ["translator"]}));
    for (who, wanted, status) in [
        (&ada, &everywhere, 201),
        (&ada, &both, 201),
        (&ada, &mixed, 201),
        (&bo, &dutch, 201),
        (&bo, &everywhere, 403),
        (&bo, &german, 403),
        (&bo, &both, 403),
        (&bo, &mixed, 403),
        (&cy, &german, 403),
        (&di, &dutch, 403),
    ] {
        let made = host.ask("/api/invites", wanted.clone(), who);
        assert_eq!(made.status, status, "{wanted:?}");
    }
    let refused = host.ask("/api/invites", everywhere, &bo);
    assert_eq!(refused.refused(), (403, "REEF-AUTH-3"));

    let seen = |who: &str| {
        let listed = host.ask("/api/invites", None, who).body;
        listed.as_array().unwrap().len()
    };
    assert_eq!([&ada, &bo, &cy, &di].map(|who| seen(who)), [4, 1, 0, 0]);
}

#[test]
fn whoever_was_invited_invites_nobody() {
    let (_, host, ada) = ada();
    let admin = json!({"name": "Eve", "roles": ["admin"]});
    let (id, link) = host.invite(admin.clone(), &ada);
    let eve = host
        .ask("/auth/invite/open", Some(token(&link)), "")
        .cookie
        .unwrap();
    let made = host.ask("/api/invites", Some(admin), &eve);
    assert_eq!(made.refused(), (403, "REEF-AUTH-3"));
    assert_eq!(host.ask("/api/invites", None, &eve).body, json!([]));
    let revoked = host.ask("/api/invites/revoke", Some(json!({ "id": id })), &eve);
    assert_eq!(revoked.refused(), (404, "REEF-AUTH-5"));
}

#[test]
fn an_admin_gives_no_role_they_do_not_hold() {
    let legal = format!(
        "{PEOPLE}[[workflow.role]]\nid = \"legal\"\n[[workflow.transition]]\nfrom = \"approved\"\nto = \"machine\"\nrole = \"legal\"\n"
    );
    let ground = Ground::new();
    let host = ground.host(&legal);
    let ada = host.sign_in(&ground, "ada@example.test");
    for wanted in [
        json!({"name": "Eve", "roles": ["legal"]}),
        json!({"name": "Eve", "locales": {"nl": ["translator", "legal"]}}),
    ] {
        let made = host.ask("/api/invites", Some(wanted), &ada);
        assert_eq!(made.refused(), (403, "REEF-AUTH-3"));
    }
    let holding = legal.replace("roles = [\"admin\"]", "roles = [\"admin\", \"legal\"]");
    let host = ground.host(&holding);
    host.invite(json!({"name": "Eve", "roles": ["legal"]}), &ada);
}

#[test]
fn an_invite_that_is_none_says_why() {
    let (_, host, ada) = ada();
    let roles = json!(["translator"]);
    let named = "An invite names who it is for, in up to 100 characters.";
    let lasting = "An invite stands from 1 to 365 days.";
    let giving = "An invite gives a role wherever it opens.";
    for (wanted, why) in [
        (json!({"name": " ", "roles": roles}), named),
        (json!({"name": "é".repeat(101), "roles": roles}), named),
        (json!({"name": "E\nve", "roles": roles}), named),
        (json!({"name": "Eve"}), giving),
        (
            json!({"name": "Eve", "roles": roles, "locales": {"nl": []}}),
            giving,
        ),
        (
            json!({"name": "Eve", "roles": ["boss"]}),
            "The workflow has no role `boss`.",
        ),
        (
            json!({"name": "Eve", "locales": {"nl": ["boss"]}}),
            "The workflow has no role `boss`.",
        ),
        (
            json!({"name": "Eve", "locales": {"fr": roles}}),
            "`fr` is not a language the project is translated into.",
        ),
        (
            json!({"name": "Eve", "locales": {"e_n": roles}}),
            "`e_n` is not a language the project is translated into.",
        ),
        (json!({"name": "Eve", "roles": roles, "days": 0}), lasting),
        (json!({"name": "Eve", "roles": roles, "days": 366}), lasting),
    ] {
        let made = host.ask("/api/invites", Some(wanted), &ada);
        assert_eq!(made.refused(), (422, "REEF-AUTH-4"));
        assert_eq!(made.body["detail"], json!(why));
    }
    for wanted in [
        json!({"name": "é".repeat(100), "roles": roles, "days": 1}),
        json!({"name": "Eve", "roles": roles, "days": 365}),
    ] {
        host.invite(wanted, &ada);
    }
}

#[test]
fn a_way_the_project_does_not_offer_is_refused_on_every_route_of_it() {
    let ground = Ground::new();
    let body = Some(token("-"));
    let invites = ground.host("");
    let links = ground.host("[editor]\nauth = [\"magic-link\"]\n");
    let email = Some(json!({"email": "ada@example.test"}));
    for told in [
        invites.ask("/auth/link", email, ""),
        invites.ask("/auth/link/check", body.clone(), ""),
        invites.ask("/auth/link/open", body.clone(), ""),
        links.ask("/auth/invite/check", body.clone(), ""),
        links.ask("/auth/invite/open", body, ""),
        links.ask("/api/invites", Some(json!({"name": "Eve"})), ""),
    ] {
        assert_eq!(told.refused(), (404, "REEF-AUTH-2"));
    }
}

#[test]
fn nobody_is_answered_as_nobody() {
    let host = Ground::new().host(PEOPLE);
    for (path, body) in [
        ("/api/invites", None),
        (
            "/api/invites",
            Some(json!({"name": "Eve", "roles": ["admin"]})),
        ),
        ("/api/invites/revoke", Some(json!({"id": "invite-1"}))),
    ] {
        assert_eq!(host.ask(path, body, "").refused(), (401, "REEF-AUTH-1"));
    }
    for (path, body) in [
        ("/auth/me", None),
        ("/auth/out", Some(json!({}))),
        ("/auth/out/everywhere", Some(json!({}))),
    ] {
        assert_eq!(host.ask(path, body, "").status, 401);
    }
}

#[test]
fn a_page_of_another_site_changes_nothing() {
    let (ground, host, ada) = ada();
    let (id, link) = host.invite(json!({"name": "Eve", "roles": ["translator"]}), &ada);
    let mailed = ground.mailed.to().len();
    for (path, body) in [
        ("/auth/link", json!({"email": "ada@example.test"})),
        ("/auth/link/check", json!({"token": "-"})),
        ("/auth/link/open", json!({"token": "-"})),
        ("/auth/invite/check", json!({ "token": link })),
        ("/auth/invite/open", json!({ "token": link })),
        ("/auth/out", json!({})),
        ("/auth/out/everywhere", json!({})),
        ("/api/invites", json!({"name": "Eve", "roles": ["admin"]})),
        ("/api/invites/revoke", json!({ "id": id })),
    ] {
        let told = host.from("https://evil.example", path, Some(body), &ada);
        assert_eq!((told.status.as_u16(), told.cookie), (403, None), "{path}");
    }
    assert_eq!(ground.mailed.to().len(), mailed);
    assert_eq!(host.who(&ada).as_deref(), Some("ada"));
    let listed = host.ask("/api/invites", None, &ada).body;
    assert_eq!(
        (listed.as_array().unwrap().len(), &listed[0]["revoked"]),
        (1, &Value::Null)
    );
}

#[test]
fn a_sign_out_ends_one_session_and_everywhere_ends_all_of_them() {
    let (ground, host, first) = ada();
    let [second, third] = [0, 1].map(|_| host.sign_in(&ground, "ada@example.test"));
    let bo = host.sign_in(&ground, "bo@example.test");
    let out = host.ask("/auth/out", Some(json!({})), &first);
    assert_eq!(
        (out.status, out.cookie.as_deref()),
        (StatusCode::NO_CONTENT, Some("__Host-session="))
    );
    assert_eq!(
        (host.who(&first), host.who(&second).as_deref()),
        (None, Some("ada"))
    );
    let out = host.ask("/auth/out/everywhere", Some(json!({})), &second);
    assert_eq!(
        (out.status, out.cookie.as_deref()),
        (StatusCode::NO_CONTENT, Some("__Host-session="))
    );
    assert_eq!((host.who(&second), host.who(&third)), (None, None));
    assert_eq!(host.who(&bo).as_deref(), Some("bo"));
}

#[test]
fn an_invite_of_a_language_the_project_dropped_opens_the_rest() {
    let (ground, host, ada) = ada();
    let (id, _) = host.invite(json!({"name": "Eve", "roles": ["translator"]}), &ada);
    let mut at = Space::new("app").all(Kind::Invite);
    at.push(id);
    let held = answered(ground.kv.get(&at)).unwrap().unwrap().unwrap();
    let mut invite = serde_json::from_slice::<Kept>(&held.value).unwrap().invite;
    invite.locales = [("e_n".to_owned(), vec!["admin".to_owned()])].into();
    assert_eq!(invite.person().roles.locales, [].into());
    assert_eq!(invite.person().roles.everywhere, [Role::new("translator")]);
}

#[test]
fn an_invite_the_store_cannot_read_or_keep_is_said_to_be() {
    let (ground, host, ada) = ada();
    let mut at = Space::new("app").all(Kind::Invite);
    at.push("invite-1".to_owned());
    let written = ground.kv.set_if(&at, b"{}".to_vec(), None);
    assert!(answered(written).unwrap().unwrap().is_some());
    let revoke = Some(json!({"id": "invite-1"}));
    let told = host.ask("/api/invites/revoke", revoke, &ada);
    assert_eq!(told.refused(), (503, "REEF-AUTH-6"));
    // One that does not read hides none that do.
    assert_eq!(host.ask("/api/invites", None, &ada).body, json!([]));

    let (_, link) = host.invite(json!({"name": "Eve", "roles": ["translator"]}), &ada);
    ground.kv.fail_next(StoreError::unavailable("it is down"));
    let told = host.ask("/auth/invite/check", Some(token(&link)), "");
    assert_eq!(told.refused(), (503, "REEF-AUTH-6"));
    // It is the sessions that are read first where one is begun.
    ground.kv.fail_next(StoreError::unavailable("it is down"));
    let told = host.ask("/auth/invite/open", Some(token(&link)), "");
    assert_eq!((told.status.as_u16(), told.cookie), (503, None));
}

#[test]
fn an_id_drawn_twice_makes_one_invite() {
    let (ground, host, ada) = ada();
    let wanted = Some(json!({"name": "Eve", "roles": ["translator"]}));
    let same = || {
        let ports = Ports {
            random: std::sync::Arc::new(lunarlight_testkit::FakeRandom::seeded(9)),
            ..ground.ports()
        };
        over(PEOPLE, ports)
    };
    assert_eq!(same().ask("/api/invites", wanted.clone(), &ada).status, 201);
    assert_eq!(same().ask("/api/invites", wanted, &ada).status, 503);
    assert_eq!(
        host.ask("/api/invites", None, &ada)
            .body
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_time_no_invite_ends_at_is_refused() {
    for (now, status) in [("9999-12-01T00:00:00Z", 422), ("6000-01-01T00:00:00Z", 500)] {
        let ground = Ground::new();
        let host = ground.host(PEOPLE);
        ground.clock.set(now.parse().unwrap());
        let cookie = ada_s(&ground);
        let wanted = json!({"name": "Eve", "roles": ["translator"], "days": 60});
        let made = host.ask("/api/invites", Some(wanted), &cookie);
        assert_eq!(made.status, status, "{now}");
    }
}

/// The cookie of a session of Ada's, begun at a time no link is signed at.
fn ada_s(ground: &Ground) -> String {
    let hash = lunarlight_token::Hash::of("ada@example.test").hex();
    let sessions = lunarlight_signin::Sessions::new().prefix("reef/app/auth");
    let (kv, subject) = (&*ground.kv, format!("ada.{}", &hash[..32]));
    let proven = answered(sessions.proving(kv, &subject)).unwrap();
    let (proven, headers) = (proven.unwrap().held(), HeaderMap::new());
    let begun = sessions.start(kv, &*ground.random, &ground.clock, &headers, &proven);
    let begun = answered(begun).unwrap().unwrap();
    let cookie = begun.cookie();
    format!("{}={}", cookie.name(), cookie.value().expose())
}

#[test]
fn an_application_of_these_routes_with_no_gate_before_them_does_not_start() {
    let app = on(App::new(Context(Csrf::new([URL]).unwrap())), &[]).unwrap();
    let refused = answered(TestHost::start(app)).unwrap().unwrap_err();
    let said = refused.to_string();
    assert!(
        said.contains("GET /auth/ways takes the sign-in, which `Gate::guard` gives"),
        "{said}"
    );
}

/// What whoever signs in by `email` to a project with `more` in its
/// `reef.toml` is told they may give by an invite.
fn gives(more: &str, email: &str) -> Value {
    let ground = Ground::new();
    let host = ground.host(more);
    let cookie = host.sign_in(&ground, email);
    host.ask("/auth/me", None, &cookie).body["invites"].clone()
}

#[test]
fn an_admin_is_told_what_they_may_give_and_everybody_else_nothing() {
    let all = json!(["admin", "reviewer", "translator"]);
    assert_eq!(
        gives(PEOPLE, "ada@example.test"),
        json!({"roles": all, "locales": {"nl": all, "de": all}, "days": 30, "most": 365})
    );
    for email in ["cy@example.test", "di@example.test"] {
        assert_eq!(gives(PEOPLE, email), Value::Null, "{email}");
    }
    // A role the admin does not hold is not theirs to give, but where they do.
    let legal = format!(
        "{PEOPLE}[[workflow.role]]\nid = \"legal\"\n[[workflow.transition]]\nfrom = \"approved\"\nto = \"machine\"\nrole = \"legal\"\n"
    )
    .replace(
        "locales = { nl = [\"admin\"] }",
        "roles = [\"legal\"]\nlocales = { nl = [\"admin\"] }",
    );
    assert_eq!(gives(&legal, "ada@example.test")["roles"], all);
    let bo = gives(&legal, "bo@example.test");
    assert_eq!(bo["roles"], json!([]));
    let held = json!({"nl": ["admin", "legal", "reviewer", "translator"]});
    assert_eq!(bo["locales"], held);
    // Nobody makes one where the project offers none.
    let links = PEOPLE.replace("[\"magic-link\", \"invite\"]", "[\"magic-link\"]");
    assert_eq!(gives(&links, "ada@example.test"), Value::Null);
}

#[test]
fn an_admin_who_was_invited_is_told_of_no_invite_they_may_make() {
    let (_, host, ada) = ada();
    let (_, link) = host.invite(json!({"name": "Eve", "roles": ["admin"]}), &ada);
    let eve = host.ask("/auth/invite/open", Some(token(&link)), "");
    let me = host.ask("/auth/me", None, &eve.cookie.unwrap()).body;
    assert_eq!((&me["name"], &me["invites"]), (&json!("Eve"), &Value::Null));
}

#[test]
fn what_an_invite_calls_somebody_is_known_after_it_ended_and_of_nobody_else() {
    let (ground, host, ada) = ada();
    let (id, _) = host.invite(json!({"name": "Eve", "roles": ["reviewer"]}), &ada);
    host.ask("/api/invites/revoke", Some(json!({ "id": id })), &ada);
    let gate = Gate::new(&crate::testing::config(PEOPLE), ground.ports()).unwrap();
    let names = gate.names();
    let ids = [id.as_str(), "ada", "invite-gone"].map(str::to_owned);
    let known = answered(names(ids.clone().into())).unwrap();
    assert_eq!(known, [(id, "Eve".to_owned())].into());
    // A store that does not answer names nobody.
    let down = || StoreError::unavailable("it is down");
    ground.kv.fail_next(down());
    let [eve, ..] = ids;
    assert_eq!(answered(names([eve].into())).unwrap(), [].into());
}

#[test]
fn an_invite_of_whoever_runs_the_server_is_told_from_one_of_somebody_with_that_id() {
    let ground = Ground::new();
    let people = PEOPLE.replace("people.ada", "people.host");
    let gate = Gate::new(&crate::testing::config(&people), ground.ports()).unwrap();
    let wanted = |name: &str| json!({"name": name, "roles": ["reviewer"]});
    let theirs = serde_json::from_value(wanted("Eve")).unwrap();
    answered(gate.host_invites(theirs)).unwrap().unwrap();
    ground.clock.advance(DAY);
    let host = ground.host(&people);
    let named = host.sign_in(&ground, "ada@example.test");
    host.invite(wanted("Fay"), &named);
    let listed = host.ask("/api/invites", None, &named).body;
    let made = |at: usize| (&listed[at]["by"], &listed[at]["host"]);
    let by = json!("host");
    assert_eq!(made(0), (&by, &json!(false)));
    assert_eq!(made(1), (&by, &json!(true)));
}
