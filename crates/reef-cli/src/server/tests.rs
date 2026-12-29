use super::*;

#[test]
fn an_option_is_read_with_its_value_either_way_and_a_switch_alone() {
    let known = ["--a", "--b"];
    let read = |arguments: &[&'static str]| options(arguments, &known, &["--c"]);
    let found = read(&["--a", "1", "--c", "--b=2=3", "--a="]);
    assert_eq!(
        found.unwrap(),
        [("--a", "1"), ("--c", ""), ("--b", "2=3"), ("--a", "")]
    );
    for (arguments, why) in [
        (&["--a"][..], "`--a` needs a value"),
        (&["--c=1"], "`--c` takes no value"),
        (&["--d", "1"], "`--d` is not an option of it"),
        (&["a"], "`a` is not an option of it"),
    ] {
        assert_eq!(read(arguments).unwrap_err(), why);
    }
}

#[test]
fn a_truth_the_api_does_not_serve_is_refused_and_so_is_a_mistake() {
    let root = std::env::temp_dir().join(format!("reef-configured-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let read = |text: &str| {
        fs::write(root.join("other.toml"), text).unwrap();
        configured(&root, Some("other.toml"))
    };
    assert!(read("[project]\nsource = \"en\"\n").is_ok());
    let Err(Stopped::Refused(store)) = read("[project]\nsource = \"en\"\ntruth = \"store\"\n")
    else {
        panic!("store truth is served");
    };
    assert!(
        store.starts_with("`truth = \"store\"` is not served yet"),
        "{store}"
    );
    let hybrid = read("[project]\nsource = \"en\"\ntruth = \"hybrid\"\n").unwrap_err();
    let said = "`truth = \"hybrid\"` is not served yet; set `truth = \"files\"` in `[project]`";
    assert_eq!(hybrid.to_string(), said);
    let mistake = read("[project]\n").unwrap_err();
    let none = configured(&root, None).unwrap_err().to_string();
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(mistake.code(), 1);
    assert_eq!(
        mistake.to_string(),
        "other.toml:1:1: `source` is missing; add `source`"
    );
    assert!(none.starts_with("reef.toml cannot be read: "), "{none}");
}

fn environment(of: &[(&str, &str)]) -> Environment {
    let pairs = of.iter();
    let vars = pairs.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    Environment {
        vars: vars.collect(),
    }
}

#[test]
fn the_server_s_own_secrets_are_no_engine_s_under_any_name() {
    let secrets = [
        ("DATABASE_URL", "postgres://reef:s3cret%2Fof-the-db@db/reef"),
        ("REEF_KEY", "key-1"),
        ("REEF_OLD_KEYS", "key-2, key-3,a-long-key"),
        ("SMTP_PASSWORD", "smtp"),
        ("POSTMARK_TOKEN", "postmark"),
        ("RESEND_API_KEY", "resend"),
        ("MAILGUN_API_KEY", "mailgun"),
        ("SMTP_USERNAME", "somebody"),
        ("REEF_URL", "https://translate.example"),
        ("PGPASSWORD", "pg-password"),
        ("POSTGRES_PASSWORD", "postgres-password"),
    ];
    let found: Vec<String> = own(&environment(&secrets)).collect();
    let database = "postgres://reef:s3cret%2Fof-the-db@db/reef";
    let expected = [
        database,
        "key-1",
        "smtp",
        "postmark",
        "resend",
        "mailgun",
        "pg-password",
        "postgres-password",
        "key-2",
        "key-3",
        "a-long-key",
        "postgres://reef:s3cret/of-the-db@db/reef",
    ];
    assert_eq!(found, expected);

    let engine = |variable: &str| {
        format!(
            "[project]\nsource = \"en\"\n[[engine]]\nid = \"x\"\nkind = \"llm\"\n\
             provider = \"anthropic\"\nmodel = \"m\"\nsecret = \"{variable}\"\n"
        )
    };
    for name in ["DATABASE_URL", "REEF_KEY", "REEF_ANYTHING", "SMTP_PASSWORD"] {
        assert!(
            reef_config::read("reef.toml", &engine(name)).is_err(),
            "{name}"
        );
    }
    let config = reef_config::read("reef.toml", &engine("COPIED")).unwrap();
    let tokens: Vec<String> = own(&environment(&secrets)).collect();
    for (value, given) in [
        ("key-3", false),
        (" key-3 ", false),
        (database, false),
        ("a-long-key,another", false),
        ("s3cret%2Fof-the-db", false),
        ("s3cret/of-the-db", false),
        ("postgres-password", false),
        ("its-own-and-long", true),
        // Too short to be more than chance.
        ("reef", true),
    ] {
        let copied = environment(&[("COPIED", value)]);
        let secrets = translate::engine_secrets(&config, &copied, &tokens);
        assert_eq!(secrets.is_ok(), given, "{value}");
    }
}

#[test]
fn a_project_s_queue_is_no_other_project_s() {
    let named = |project: &str| {
        let queue: Queue<reef_server::hook::Pushed> =
            queue(PUSHES, "of.a.test", &Space::new(project)).unwrap();
        let name = queue.name().as_str().to_owned();
        let source = queue.envelope().source().replace("/reef/", "pushes-");
        assert_eq!(
            (source, queue.envelope().event_type()),
            (name.clone(), "of.a.test")
        );
        name
    };
    assert_eq!(named("App one/é"), named("App one/é"));
    assert_ne!(named("a"), named("b"));
    assert!(named("a").starts_with("pushes-"));
}

#[test]
fn a_password_that_is_escaped_badly_is_withheld_all_the_same() {
    let address = "postgres://reef:100%-s3cret%2Fpass@db/reef";
    let found: Vec<String> = own(&environment(&[("DATABASE_URL", address)])).collect();
    let read = "postgres://reef:100%-s3cret/pass@db/reef";
    assert_eq!(found, [address, read]);
}
