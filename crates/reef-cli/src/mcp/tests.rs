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
        let (reef, unbuilt) = reef(&root, config, &environment(vars)).await?;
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
