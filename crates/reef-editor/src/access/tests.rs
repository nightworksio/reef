use super::*;
use crate::api::{Answer, Somebody};
use crate::invites::choose;

fn answer<T: serde::de::DeserializeOwned>(body: &str) -> T {
    let answer = Answer {
        status: 200,
        body: body.to_owned(),
    };
    answer.read().unwrap()
}

fn signed(keys: &str) -> Who {
    let body = format!(r#"{{"id":"cy","roles":[],"locales":{{}}{keys}}}"#);
    Who::Signed(answer::<Box<Somebody>>(&body))
}

const OPENS: &str =
    r#","keys":{"address":"https://a.test/mcp","uses":["read","add"],"days":90,"most":365}"#;

#[test]
fn whoever_is_told_what_a_key_may_do_has_a_page_of_them() {
    let opens = Keyless::or(&signed(OPENS)).unwrap();
    assert_eq!(opens.address, "https://a.test/mcp");
    assert_eq!((opens.days, opens.most), (90, 365));
    // Reading is nothing to choose.
    assert_eq!(opens.choices().collect::<Vec<_>>(), ["add"]);
    assert_eq!(Keyless::or(&signed("")), Err(Keyless::Unserved));
    assert_eq!(Keyless::or(&Who::Here), Err(Keyless::Here));
}

#[test]
fn what_is_filled_in_is_sent_for_the_server_to_judge() {
    let mut form = Form::new(&Keyless::or(&signed(OPENS)).unwrap());
    let sent = |form: &Form| {
        let request = Request::key(&form.wanted());
        assert_eq!(format!("{request:?}"), "POST /api/keys");
        request.body.unwrap()
    };
    assert_eq!(sent(&form), r#"{"days":90,"name":"","uses":[]}"#);
    form.name = "Laptop".to_owned();
    choose(&mut form.uses, "add", true);
    for (typed, days) in [(" 7 ", "7"), ("400", "400"), ("", "0"), ("99999", "0")] {
        form.days = typed.to_owned();
        let all = format!(r#"{{"days":{days},"name":"Laptop","uses":["add"]}}"#);
        assert_eq!(sent(&form), all);
    }
}

#[test]
fn the_keys_are_read_and_one_is_revoked_by_its_id() {
    assert_eq!(format!("{:?}", Request::keys()), "GET /api/keys");
    let revoke = Request::drop_key("1f");
    assert_eq!(format!("{revoke:?}"), "POST /api/keys/revoke");
    assert_eq!(revoke.body.unwrap(), r#"{"id":"1f"}"#);
    let keys: Vec<Key> = answer(
        r#"[{"id":"1f","name":"Laptop","uses":["read"],"created":1,"expires":2,"stands":true},
            {"id":"2f","name":"CI","uses":["read"],"created":1,"expires":2,"used":1,"stands":false}]"#,
    );
    assert_eq!((keys[0].name.as_str(), keys[0].used), ("Laptop", None));
    assert_eq!((keys[1].used, keys[1].stands), (Some(1), false));
}

#[test]
fn a_key_is_read_and_never_shown_by_what_holds_it() {
    let made: Made = answer(
        r#"{"secret":"reef_s3cr3t","key":{"id":"1f","name":"Laptop","uses":["read"],"created":1,"expires":2,"stands":true}}"#,
    );
    assert_eq!(made.secret.expose(), "reef_s3cr3t");
    assert_eq!(made.key.id, "1f");
    assert!(!format!("{made:?}").contains("s3cr3t"));
}
