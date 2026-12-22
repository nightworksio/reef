use super::*;

#[test]
fn a_key_is_taken_out_of_what_a_service_said_and_an_empty_one_takes_nothing() {
    let without = |key: Option<&str>| {
        let key = key.map(|key| Secret::named("KEY", key.to_owned()));
        without_key("no account: k-41", key.as_ref())
    };
    assert_eq!(without(Some("k-41")), format!("no account: {REDACTED}"));
    assert_eq!(without(Some("")), "no account: k-41");
    assert_eq!(without(None), "no account: k-41");
}
