//! Setting the engines up: each with its key and its egress policy, and
//! what `reef doctor` says of them.

use std::time::Duration;

use lunarlight_doctor::Report;
use lunarlight_egress::{Outward, Timeout};
use reef_engines::{Mt, Unbuilt, build, keys, policy};

use super::*;

const EMPTY: &str = r#"{"version": 1, "exchanges": []}"#;

#[test]
fn an_engine_without_its_key_is_left_out_and_said_why_without_a_value() {
    let config = config("");
    let wire = Wire::new(EMPTY);
    let secrets = FakeSecrets::default().with("ANTHROPIC_API_KEY", "test-anthropic");
    let (built, unbuilt) = now(build(&config, &secrets, network(&wire)));
    let ids: Vec<&str> = built.keys().map(String::as_str).collect();
    assert_eq!(ids, ["claude", "ollama"]);
    let gpt = &unbuilt[unbuilt
        .iter()
        .position(|unbuilt| unbuilt.engine == "gpt")
        .expect("gpt")];
    assert_eq!(
        gpt.to_string(),
        "the engine `gpt` cannot be asked: its key: no secret is named OPENAI_API_KEY; \
         set it where this platform keeps secrets"
    );
    assert_eq!(unbuilt.len(), 6);
    wire.finish();
}

#[test]
fn an_engine_whose_client_cannot_be_made_is_left_out() {
    let config = config("");
    let wire = Wire::new(EMPTY);
    let (built, unbuilt) = now(build(&config, &secrets(), network_with(&wire, None)));
    assert!(built.is_empty());
    assert_eq!(
        unbuilt[0],
        Unbuilt {
            engine: "azure".to_owned(),
            why: "its client: no roots".to_owned(),
        }
    );
    assert_eq!(unbuilt.len(), 8);
    wire.finish();
}

#[test]
fn only_an_engine_at_a_url_of_the_project_may_be_on_the_internal_network() {
    let config = config("");
    let outward = |id: &str| policy(&config.engines[id]).outward;
    assert_eq!(outward("ollama"), Outward::InternalAllowed);
    assert_eq!(outward("libre"), Outward::InternalAllowed);
    for id in ["claude", "gpt", "mistral", "deepl", "google", "azure"] {
        assert_eq!(outward(id), Policy::STANDARD.outward, "{id}");
    }
}

#[test]
fn an_engine_may_send_nothing_for_as_long_as_its_timeout() {
    let config = config(
        "[[engine]]\nid = \"slow\"\nkind = \"deepl\"\nsecret = \"DEEPL_KEY\"\ntimeout = 90\n",
    );
    for (id, seconds) in [("claude", 120), ("deepl", 30), ("slow", 90)] {
        let policy = policy(&config.engines[id]);
        let timeout = Duration::from_secs(seconds);
        assert_eq!(policy.total.map(Timeout::get), Some(timeout), "{id}");
        assert_eq!(policy.longest_wait().get(), timeout, "{id}");
    }
}

#[test]
fn a_key_no_header_carries_is_refused_before_anything_is_asked() {
    let config = config("");
    let wire = Wire::new(EMPTY);
    let secrets = FakeSecrets::default()
        .with("ANTHROPIC_API_KEY", "test-anthropic\n")
        .with("DEEPL_KEY", "test-deepl\n");
    let (built, unbuilt) = now(build(&config, &secrets, network(&wire)));
    let ids: Vec<&str> = built.keys().map(String::as_str).collect();
    assert_eq!(ids, ["ollama"]);
    for id in ["claude", "deepl"] {
        let refused = unbuilt.iter().find(|unbuilt| unbuilt.engine == id);
        let why = &refused.expect("it has no engine").why;
        assert!(why.contains("credential"), "{why}");
        assert!(!why.contains("test-"), "{why}");
    }
    wire.finish();
}

#[test]
fn a_request_the_policy_refuses_is_never_sent() {
    let config = config("");
    let wire = Wire::new(EMPTY);
    let nowhere = network_with(&wire, Some(FakeResolver::default));
    let (built, _) = now(build(&config, &secrets(), nowhere));
    for engine in ["claude", "azure"] {
        let payload = Project::new().payload(&config, engine, "invoices.title", "nl");
        let (answered, spent) = ask_counting(&built[engine], &payload);
        let Err(EngineError::Unanswered(why)) = answered else {
            panic!("{answered:?}");
        };
        assert_ne!(why, "");
        assert_eq!(spent, 0, "what was never sent costs nothing");
    }
    assert_eq!(wire.bodies(), [] as [String; 0]);
    wire.finish();
}

#[test]
fn the_doctor_names_an_engine_without_its_key_and_the_variable_to_set() {
    let config = config("");
    let secrets = FakeSecrets::default().with("DEEPL_KEY", "test-deepl");
    let mut report = Report::new("reef");
    now(keys(&config, &secrets, &mut report));
    let checks = report.checks();
    assert_eq!(checks.len(), 7, "ollama has no key to have");
    assert!(
        checks
            .iter()
            .all(|checked| checked.id() == "engines" && checked.title() == "The engines")
    );
    let deepl = checks
        .iter()
        .find(|checked| checked.finding().what().contains("`deepl`"))
        .expect("deepl");
    assert_eq!(deepl.finding().what(), "the engine `deepl` has its key");
    let claude = checks[1].finding();
    assert_eq!(
        claude.what(),
        "the engine `claude` has no key: no secret is named ANTHROPIC_API_KEY; \
         set it where this platform keeps secrets"
    );
    assert_eq!(
        claude.means(),
        Some("It is never asked: a route that names it goes on to the next engine.")
    );
    assert_eq!(claude.todo(), Some("set `ANTHROPIC_API_KEY`"));
    assert!(!format!("{report:?}").contains("test-deepl"));
}

#[test]
fn a_language_model_is_no_translation_api() {
    let config = config("");
    let wire = Wire::new(EMPTY);
    let claude = &config.engines["claude"];
    let http = Egress::new(&wire, resolver(), Policy::STANDARD);
    assert!(Mt::new("claude", &claude.service, &claude.settings, None, http).is_err());
    wire.finish();
}

#[test]
fn an_error_says_what_happened_in_words() {
    let said = |error: EngineError| error.to_string();
    let status = EngineError::Status {
        status: 429,
        said: "slow down".to_owned(),
    };
    let over = EngineError::OverBudget {
        size: 900,
        most: 800,
    };
    assert_eq!(
        said(EngineError::Unanswered("timed out".to_owned())),
        "nothing answered: timed out"
    );
    assert_eq!(said(status), "the service answered 429: slow down");
    assert_eq!(
        said(EngineError::Malformed("no id".to_owned())),
        "the answer cannot be read: no id"
    );
    assert_eq!(
        said(EngineError::Refused("no".to_owned())),
        "the model declined: no"
    );
    assert_eq!(
        said(EngineError::Truncated),
        "the answer was cut off at its most tokens"
    );
    assert_eq!(
        said(over),
        "the message alone costs 900, more than the 800 a request may"
    );
    assert_eq!(
        said(EngineError::Withheld),
        "the message had something redacted, so it was not sent"
    );
    assert_eq!(
        said(EngineError::Unready("no key".to_owned())),
        "the engine cannot be asked: no key"
    );
    assert_eq!(
        said(EngineError::Unsendable("U+0001".to_owned())),
        "the message cannot be sent: U+0001"
    );
    assert_eq!(said(EngineError::Queued), "a person was asked");
}

#[test]
fn an_engine_at_a_url_with_a_login_is_left_out_and_the_login_is_not_shown() {
    let mut config = config("");
    let url = "https://someone:hunter2@translate.example/v1";
    for engine in config.engines.values_mut() {
        match &mut engine.service {
            reef_config::Service::Llm {
                provider: reef_config::Provider::OpenaiCompatible { url: at },
                ..
            }
            | reef_config::Service::Libretranslate { url: at } => url.clone_into(at),
            _ => {}
        }
    }
    let wire = Wire::new(EMPTY);
    let (built, unbuilt) = now(build(&config, &secrets(), network(&wire)));
    assert_eq!(built.len(), 6);
    let left_out: Vec<&str> = unbuilt.iter().map(|one| one.engine.as_str()).collect();
    assert_eq!(left_out, ["libre", "ollama"]);
    for one in &unbuilt {
        assert!(!one.to_string().contains("hunter2"), "{one}");
    }
    wire.finish();
}
