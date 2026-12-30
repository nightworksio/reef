use super::*;

fn environment(of: &[(&str, &str)]) -> Environment {
    let pairs = of.iter();
    Environment {
        vars: pairs
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    }
}

fn config(more: &str) -> Config {
    reef_config::read("reef.toml", &format!("[project]\nsource = \"en\"\n{more}")).unwrap()
}

fn said<T>(outcome: Result<T, Stopped>) -> String {
    outcome.map_or_else(|stopped| stopped.to_string(), |_| "nothing".to_owned())
}

#[test]
fn a_store_is_the_one_both_settings_name() {
    let named = |address: &str| Backend::from_address(Secret::new(address.to_owned())).unwrap();
    let (sqlite, memory) = (named("sqlite:reef.db"), Backend::Memory);
    let postgres = named("postgres://reef@db/reef");
    for (more, agrees) in [
        ("", [true, true, false]),
        ("[store]\nbackend = \"sqlite\"\n", [true, true, false]),
        ("[store]\nbackend = \"postgres\"\n", [false, false, true]),
        ("[store]\nbackend = \"d1\"\n", [false, false, false]),
    ] {
        let config = config(more);
        let found = [&sqlite, &memory, &postgres].map(|named| agreed(&config, named).is_ok());
        assert_eq!(found, agrees, "{more}");
    }
    let differs = said(agreed(&config(""), &postgres));
    assert!(differs.starts_with("`backend` in `[store]` and DATABASE_URL name different"));
}

#[test]
fn a_project_is_named_or_the_one_of_its_store() {
    assert_eq!(space(&environment(&[])).project(), "default");
    assert_eq!(space(&environment(&[(PROJECT, "app")])).project(), "app");
}

#[test]
fn what_is_not_set_is_named_with_what_it_is() {
    let set = environment(&[(KEY, "k"), (URL, "")]);
    assert_eq!(required(&set, KEY, KEY_IS), Ok("k"));
    assert_eq!(
        said(required(&set, URL, "the origin")),
        "REEF_URL is not set: the origin"
    );
}

#[test]
fn mail_is_set_up_only_where_a_link_is_mailed_and_what_is_wrong_is_said_at_once() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let told =
        |more: &str, of: &[(&str, &str)]| runtime.block_on(told(&config(more), &environment(of)));
    let store = ("DATABASE_URL", "sqlite::memory:");
    assert!(told("", &[store]).unwrap().1.is_none());
    let links = "[editor]\nauth = [\"magic-link\"]\n";
    let postmark = [
        store,
        ("MAIL_THROUGH", "postmark"),
        ("MAIL_FROM", "reef@example.test"),
        ("POSTMARK_TOKEN", "k"),
    ];
    assert!(told(links, &postmark).unwrap().1.is_some());
    assert_eq!(
        said(told(
            links,
            &[("PORT", "x"), ("TRUSTED_PROXIES", "10.0.0.0/8")]
        )),
        format!(
            "5 settings cannot be used: DATABASE_URL is missing; PORT is not a whole number from \
             0 to 65535; FORWARDED_HEADER is missing; MAIL_THROUGH is missing; MAIL_FROM is \
             missing. What each is: {SETTINGS}"
        )
    );
}

#[test]
fn each_provider_has_a_secret() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let told =
        |more: &str, of: &[(&str, &str)]| runtime.block_on(told(&config(more), &environment(of)));
    let more = "[editor]\nauth = [\"github\", \"gitlab\", \"oidc\"]\n\
                [editor.github]\nclient_id = \"a\"\n\
                [editor.gitlab]\nclient_id = \"b\"\nurl = \"https://git.example\"\nconfirms_email = true\n\
                [editor.oidc]\nclient_id = \"c\"\nissuer = \"https://id.example\"\n";
    let store = ("DATABASE_URL", "sqlite::memory:");
    assert_eq!(
        said(told(more, &[store, ("REEF_GITLAB_SECRET", "s3cr3t")])),
        format!(
            "2 settings cannot be used: REEF_GITHUB_SECRET is missing; REEF_OIDC_SECRET is \
             missing. What each is: {SETTINGS}"
        )
    );
    let all = [
        store,
        ("REEF_GITHUB_SECRET", "s3cr3t"),
        ("REEF_GITLAB_SECRET", "s3cr3t"),
        ("REEF_OIDC_SECRET", "s3cr3t"),
    ];
    let secrets = told(more, &all).unwrap().2;
    assert!(!format!("{secrets:?}").contains("s3cr3t"), "{secrets:?}");
    assert_eq!(secrets.len(), 3);
}
