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
        lunarlight_mcp::Revision::LATEST,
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

/// The same, with the hosts `trusted`.
fn trusting(
    test: &str,
    more: &str,
    vars: &[(&str, &str)],
    trusted: &[&str],
) -> Result<(String, Vec<String>), Stopped> {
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
        let (reef, unbuilt) = reef(&root, config, &environment(vars), trusted).await?;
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
    for other in ["engine.example", "engine.example:443", "example:8443", ""] {
        assert_eq!(unbuilt(there, &[other]), refused, "{other}");
    }
    for its in ["engine.example:8443", "Engine.Example:8443"] {
        assert_eq!(unbuilt(there, &["localhost", its]), [""; 0], "{its}");
    }
}

#[test]
fn a_host_is_where_an_address_leads_and_not_what_it_looks_like() {
    for (url, expected) in [
        ("http://localhost:11434/v1", Some("localhost:11434")),
        ("https://engine.example/v1", Some("engine.example")),
        ("http://[::1]:5000", Some("[::1]:5000")),
        (
            "http://localhost:11434@evil.example/v1",
            Some("evil.example"),
        ),
        ("http://evil.example\\@localhost:11434/", None),
        ("/v1", None),
        ("", None),
    ] {
        assert_eq!(at(url).as_deref(), expected, "{url}");
    }
    let unknown = untrusted("own", None);
    assert!(
        unknown.ends_with("with `--engine-host <host:port>`"),
        "{unknown}"
    );
}
