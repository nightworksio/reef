use super::*;
use crate::api::{Answer, Somebody};

fn texts(of: &[&str]) -> Vec<String> {
    of.iter().map(|text| (*text).to_owned()).collect()
}

/// What an admin of Dutch and German may give, who is a lawyer in Dutch.
fn gives(everywhere: &[&str]) -> Gives {
    let locales = [
        ("de", texts(&["admin", "translator"])),
        ("nl", texts(&["admin", "legal", "translator"])),
    ];
    Gives {
        roles: texts(everywhere),
        locales: locales
            .map(|(locale, roles)| (locale.to_owned(), roles))
            .into(),
        days: 30,
        most: 365,
    }
}

fn sent(form: &Form, gives: &Gives) -> String {
    let request = Request::invite(&form.wanted(gives));
    assert_eq!(format!("{request:?}"), "POST /api/invites");
    request.body.unwrap()
}

#[test]
fn a_form_offers_the_roles_that_are_theirs_wherever_it_opens() {
    let gives = gives(&["translator"]);
    let mut form = Form::new(&gives);
    assert_eq!((form.days.as_str(), form.locales.len()), ("30", 0));
    assert_eq!(form.offered(&gives), ["admin", "legal", "translator"]);
    choose(&mut form.locales, "nl", true);
    assert_eq!(form.offered(&gives), ["admin", "legal", "translator"]);
    choose(&mut form.locales, "de", true);
    assert_eq!(form.offered(&gives), ["admin", "translator"]);
    choose(&mut form.locales, "nl", false);
    assert_eq!(form.offered(&gives), ["admin", "translator"]);
    form.everywhere = true;
    assert_eq!(form.offered(&gives), ["translator"]);
}

#[test]
fn a_language_is_chosen_where_there_is_no_other() {
    let mut one = gives(&[]);
    assert!(Form::new(&one).locales.is_empty());
    one.locales.remove("de");
    assert_eq!(Form::new(&one).locales, ["nl".to_owned()].into());
    one.roles = texts(&["translator"]);
    assert!(Form::new(&one).locales.is_empty());
}

#[test]
fn what_is_filled_in_is_sent_for_the_server_to_judge() {
    let gives = gives(&["translator"]);
    let mut form = Form::new(&gives);
    let nothing = r#"{"days":30,"locales":{},"name":"","roles":[]}"#;
    assert_eq!(sent(&form, &gives), nothing);

    form.name = "Eve".to_owned();
    form.roles = ["legal", "translator"].map(str::to_owned).into();
    form.locales = ["de", "nl"].map(str::to_owned).into();
    // A role chosen before a language it is not theirs in is not sent.
    let two = r#"{"days":30,"locales":{"de":["translator"],"nl":["translator"]},"name":"Eve","roles":[]}"#;
    assert_eq!(sent(&form, &gives), two);

    form.everywhere = true;
    for (typed, days) in [(" 7 ", "7"), ("400", "400"), ("", "0"), ("99999", "0")] {
        form.days = typed.to_owned();
        let all =
            format!(r#"{{"days":{days},"locales":{{}},"name":"Eve","roles":["translator"]}}"#);
        assert_eq!(sent(&form, &gives), all);
    }
}

#[test]
fn the_invites_are_read_and_one_is_revoked_by_its_id() {
    assert_eq!(format!("{:?}", Request::invites()), "GET /api/invites");
    let revoke = Request::revoke("invite-1");
    assert_eq!(format!("{revoke:?}"), "POST /api/invites/revoke");
    assert_eq!(revoke.body.unwrap(), r#"{"id":"invite-1"}"#);
    let answer = Answer {
        status: 200,
        body: r#"[{"id":"invite-1","name":"Eve","roles":[],"locales":{"nl":["reviewer"]},"by":"ada","at":"a","until":"u","revoked":null,"stands":true,"host":false}]"#.to_owned(),
    };
    let read: Vec<Invite> = answer.read().unwrap();
    assert_eq!((read[0].name.as_str(), read[0].stands), ("Eve", true));
}

#[test]
fn a_link_is_read_and_never_shown_by_what_holds_it() {
    let answer = Answer {
        status: 201,
        body: r#"{"invite":{"name":"Eve","id":"invite-1"},"link":"https://a.test/invite#s3cr3t"}"#
            .to_owned(),
    };
    let made: Made = answer.read().unwrap();
    assert_eq!(made.link.expose(), "https://a.test/invite#s3cr3t");
    assert_eq!(
        (made.invite.id.as_str(), made.invite.name.as_str()),
        ("invite-1", "Eve")
    );
    assert!(!format!("{made:?} {answer:?}").contains("s3cr3t"));
    let wrong = Answer {
        status: 201,
        body: r#"{"invite":{"name":"Eve","id":"invite-1"},"link":1}"#.to_owned(),
    };
    assert!(wrong.read::<Made>().is_err());
}

#[test]
fn why_somebody_invites_nobody_is_told_apart() {
    let ways = |way: &str| Ways {
        ways: texts(&[way]),
        providers: [].into(),
    };
    let somebody = Answer {
        status: 200,
        body: r#"{"id":"cy","roles":[],"locales":{}}"#.to_owned(),
    };
    let somebody = Who::Signed(somebody.read::<Box<Somebody>>().unwrap());
    assert_eq!(Barred::of(&Who::Here, &ways("invite")), Barred::Here);
    assert_eq!(Barred::of(&somebody, &ways("invite")), Barred::Theirs);
    let unoffered = Barred::of(&somebody, &ways("magic-link"));
    assert_eq!(unoffered, Barred::Unoffered);
}
