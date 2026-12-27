use std::fs;

use lunarlight_mcp::{Session, Step};

use super::*;

const PROJECT: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
                       [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n\n\
                       [[engine]]\nid = \"deepl\"\nkind = \"deepl\"\nsecret = \"DEEPL_KEY\"\n";

fn environment(vars: &[(&str, &str)]) -> Environment {
    let vars = vars.iter();
    Environment {
        vars: vars
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    }
}

/// What a client reads that has `reef` search for `the`.
async fn replied(reef: &Reef) -> String {
    let server = reef.server().unwrap();
    let mut session = Session::resumed(
        lunarlight_mcp::Revision::GREETED,
        lunarlight_mcp::Phase::Ready,
    );
    let call = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"words":"the"}}}"#;
    let steps = session.receive(&server, call);
    let [Step::Ask(asked)] = steps.as_slice() else {
        panic!("{steps:?}");
    };
    let outcome = reef.answer(asked.ask()).await;
    let reply = session.answer(&server, asked.ticket(), &outcome);
    reply.unwrap().unwrap()
}

/// What `search` answers for `the`, in a project whose one text holds each
/// secret of `vars`, and why each engine was not set up.
fn searched(
    test: &str,
    more: &str,
    vars: &[(&str, &str)],
) -> Result<(String, Vec<String>), Stopped> {
    trusting(test, more, vars, &[])
}

/// The same, with the hosts `hosts`, and `A_SECRET` a key.
fn trusting(
    test: &str,
    more: &str,
    vars: &[(&str, &str)],
    hosts: &[&str],
) -> Result<(String, Vec<String>), Stopped> {
    let trusted = Trusted {
        hosts: hosts.to_vec(),
        keys: vec!["A_SECRET"],
    };
    let root = std::env::temp_dir().join(format!("reef-mcp-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("lang")).unwrap();
    let secrets: Vec<&str> = vars.iter().map(|(_, value)| *value).collect();
    let english = format!(
        "{{\"a\": \"the {} ends, password: open\"}}\n",
        secrets.join(" and ")
    );
    fs::write(root.join("lang/en.json"), english).unwrap();
    let config = reef_config::read("reef.toml", &format!("{PROJECT}{more}")).unwrap();
    let answered = server::blocking(async {
        let (reef, unbuilt) = reef(&root, config, &environment(vars), &trusted).await?;
        Ok((replied(&reef).await, unbuilt))
    });
    fs::remove_dir_all(root).unwrap();
    answered
}

#[test]
fn no_secret_the_process_holds_is_in_an_answer_and_a_text_is_as_it_is() {
    let vars = [
        ("DEEPL_KEY", "a-key-of-deepl-1"),
        ("GITHUB_TOKEN", "a-token-of-a-forge-2"),
        ("REEF_KEY", "a-key-of-the-server-3"),
    ];
    let (said, unbuilt) = searched("closed", "", &vars).unwrap();
    for (name, value) in vars {
        assert!(!said.contains(value), "{name}: {said}");
    }
    assert!(said.contains("[REDACTED]"), "{said}");
    // What only looks like a secret is the project's text.
    assert!(said.contains("password: open"), "{said}");
    assert_eq!(unbuilt, [""; 0]);
}

#[test]
fn an_engine_is_set_up_only_where_translate_is_open() {
    // Its key is not there: nobody asks for it while the tool is closed.
    assert_eq!(searched("keyless", "", &[]).unwrap().1, [""; 0]);
    let open = "[mcp]\ntranslate = true\n";
    let (_, unbuilt) = searched("open", open, &[]).unwrap();
    assert_eq!(unbuilt.len(), 1);
    assert!(
        unbuilt[0].starts_with("the engine `deepl` cannot be asked: "),
        "{unbuilt:?}"
    );
    // One is never given the forge's token.
    let same = [
        ("DEEPL_KEY", "ghs_a_token"),
        ("GITHUB_TOKEN", "ghs_a_token"),
    ];
    let refused = searched("token", open, &same).unwrap_err();
    assert!(
        refused.to_string().contains("which no engine is sent"),
        "{refused}"
    );
    assert!(searched("unasked", "", &same).is_ok());
}

#[test]
fn an_engine_where_the_project_says_is_asked_only_where_its_host_is_trusted() {
    let vars = [
        ("DEEPL_KEY", "a-key-of-deepl-1"),
        ("A_SECRET", "a-secret-of-theirs"),
    ];
    let own = |url: &str| {
        format!(
            "[mcp]\ntranslate = true\n\
             [[engine]]\nid = \"own\"\nkind = \"llm\"\nprovider = \"openai-compatible\"\n\
             url = \"{url}\"\nmodel = \"m\"\nsecret = \"A_SECRET\"\n\
             [[engine]]\nid = \"libre\"\nkind = \"libretranslate\"\nurl = \"{url}\"\n"
        )
    };
    let unbuilt = |url: &str, trusted: &[&str]| {
        let set_up = trusting("own", &own(url), &vars, trusted);
        set_up.unwrap().1
    };
    let there = "https://engine.example:8443/v1";
    let why = |id: &str| {
        format!(
            "the engine `{id}` cannot be asked: `reef.toml` chooses its address, \
             `engine.example:8443`; where you trust it, start `reef mcp` with \
             `--engine-host engine.example:8443`"
        )
    };
    // The one at an address of its own service needs nobody's word.
    let refused = [why("libre"), why("own")];
    assert_eq!(unbuilt(there, &[]), refused);
    for other in [
        "engine.example",
        "http://engine.example:8443",
        "example:8443",
        "",
    ] {
        assert_eq!(unbuilt(there, &[other]), refused, "{other}");
    }
    for its in ["engine.example:8443", "https://Engine.Example:8443"] {
        assert_eq!(unbuilt(there, &["localhost", its]), [""; 0], "{its}");
    }
}

#[test]
fn a_host_is_where_an_address_leads_and_not_what_it_looks_like() {
    for (url, expected) in [
        ("http://localhost:11434/v1", Some("localhost:11434")),
        ("http://127.0.0.1:80", Some("127.0.0.1")),
        ("http://[::1]:5000", Some("[::1]:5000")),
        ("https://engine.example/v1", Some("engine.example")),
        ("https://engine.example:443", Some("engine.example")),
        ("https://engine.example:80", Some("engine.example:80")),
        // Nothing of it is encrypted, and it says so.
        ("http://engine.example/v1", Some("http://engine.example")),
        (
            "http://engine.example:443",
            Some("http://engine.example:443"),
        ),
        ("http://localhost@evil.example", Some("http://evil.example")),
        ("http://evil.example\\@localhost:11434/", None),
        ("ftp://engine.example", None),
        ("/v1", None),
        ("", None),
    ] {
        assert_eq!(at(url).as_deref(), expected, "{url}");
    }
    let (secure, plain) = ("engine.example", "http://engine.example");
    assert!(is_at(secure, secure) && is_at("https://Engine.Example", secure));
    assert!(!is_at(secure, plain) && !is_at(plain, secure) && is_at(plain, plain));
}

#[test]
fn a_service_is_given_its_usual_key_or_one_that_somebody_vouched_for() {
    let doubts = |kind: &str, key: &str, keys: &[&str]| {
        let engine = format!("[[engine]]\nid = \"e\"\n{kind}\nsecret = \"{key}\"\n");
        let text = format!("[project]\nsource = \"en\"\n{engine}");
        let config = reef_config::read("reef.toml", &text).unwrap();
        let trusted = Trusted {
            hosts: Vec::new(),
            keys: keys.to_vec(),
        };
        let mut engines = config.engines.values();
        trusted.doubts(engines.next().unwrap())
    };
    let llm = |provider: &str| format!("kind = \"llm\"\nprovider = \"{provider}\"\nmodel = \"m\"");
    let services = [
        (
            "kind = \"deepl\"".to_owned(),
            vec!["DEEPL_KEY", "DEEPL_API_KEY"],
        ),
        (
            llm("anthropic"),
            vec!["ANTHROPIC_API_KEY", "CLAUDE_API_KEY"],
        ),
        (llm("openai"), vec!["OPENAI_API_KEY"]),
        (llm("mistral"), vec!["MISTRAL_API_KEY"]),
    ];
    for (kind, names) in &services {
        for name in names {
            assert_eq!(doubts(kind, name, &[]), None, "{kind} {name}");
        }
        let why = doubts(kind, "AWS_SECRET_ACCESS_KEY", &["ANOTHER"]).unwrap();
        assert!(
            why.ends_with("start `reef mcp` with `--engine-key AWS_SECRET_ACCESS_KEY`"),
            "{why}"
        );
        let vouched = ["AWS_SECRET_ACCESS_KEY"];
        assert_eq!(doubts(kind, vouched[0], &vouched), None, "{kind}");
    }
    // A name that only has the service's in it may be another's.
    let (openai, other) = (llm("openai"), "AZURE_OPENAI_KEY");
    assert!(doubts(&openai, other, &[]).is_some());
    assert_eq!(doubts(&openai, other, &[other]), None);
    // What is no address is trusted by nobody's word.
    let text = format!("{PROJECT}[mcp]\ntranslate = true\n");
    let config = reef_config::read("reef.toml", &text).unwrap();
    let mut engine = config.engines.into_values().next().unwrap();
    engine.service = Service::Libretranslate { url: String::new() };
    let trusted = Trusted {
        hosts: vec!["", "<host:port>"],
        keys: Vec::new(),
    };
    let why = trusted.doubts(&engine).unwrap();
    assert!(why.ends_with("with `--engine-host <host:port>`"), "{why}");
    // An address that is trusted is not given whatever a project names.
    let url = "http://localhost:5000".to_owned();
    engine.service = Service::Libretranslate { url };
    let mut trusted = Trusted {
        hosts: vec!["localhost:5000"],
        keys: Vec::new(),
    };
    let why = trusted.doubts(&engine).unwrap();
    assert!(why.ends_with("with `--engine-key DEEPL_KEY`"), "{why}");
    trusted.keys.push("DEEPL_KEY");
    assert_eq!(trusted.doubts(&engine), None);
    engine.variable = None;
    trusted.keys.clear();
    assert_eq!(trusted.doubts(&engine), None);
    let service = Service::Llm {
        provider: Provider::OpenaiCompatible { url: String::new() },
        model: String::new(),
    };
    assert_eq!(usual(&service), [""; 0]);
    assert!(usual(&Service::Google).contains(&"GOOGLE_TRANSLATE_KEY"));
    assert!(usual(&Service::Azure).contains(&"AZURE_TRANSLATOR_KEY"));
}
