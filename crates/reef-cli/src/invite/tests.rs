use super::*;

#[test]
fn one_thing_is_asked_at_a_time() {
    let wanted = Wanted {
        name: "Eve".to_owned(),
        roles: vec!["translator".to_owned()],
        locales: [(
            "nl".to_owned(),
            vec!["admin".to_owned(), "legal".to_owned()],
        )]
        .into(),
        days: 30,
    };
    let arguments = [
        "--config=r.toml",
        "--name=Eve",
        "--role=translator",
        "--locale=nl=admin",
        "--locale=nl=legal",
    ];
    assert_eq!(
        asked(&arguments),
        Ok((Some("r.toml"), Asked::Invite(wanted)))
    );
    assert_eq!(asked(&["--list"]), Ok((None, Asked::List)));
    let revoke = Asked::Revoke("invite-1".to_owned());
    assert_eq!(asked(&["--revoke", "invite-1"]), Ok((None, revoke)));
    let one = "name one thing to do: `--name`, `--list` or `--revoke`";
    for (arguments, why) in [
        (&[][..], one),
        (&["--role=admin"], one),
        (&["--list", "--list"], one),
        (&["--list", "--name=Eve"], one),
        (&["--list", "--role=admin"], one),
        (&["--list", "--locale=nl=admin"], one),
        (&["--list", "--days=3"], one),
        (&["--name=Eve", "--locale=nl"], "`nl` is no `<tag>=<role>`"),
        (&["--name=Eve", "--days=x"], "`x` is no number of days"),
        (&["--name"], "`--name` needs a value"),
    ] {
        assert_eq!(asked(arguments).unwrap_err(), why, "{arguments:?}");
    }
}
