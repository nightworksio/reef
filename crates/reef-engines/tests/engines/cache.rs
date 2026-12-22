//! The cache: nothing is paid for twice, and nothing is taken for another
//! question's answer.

use reef_engines::{Attempt, Cache, CacheError, InMemory, Jsonl, Said, key};

use super::*;

fn answer(engine: &str, text: &str) -> Proposal {
    Proposal {
        engine: engine.to_owned(),
        texts: vec![Said::new("", text)],
        confidence: Some(90),
        note: Some("short".to_owned()),
    }
}

#[test]
fn a_key_is_made_of_everything_that_made_the_answer() {
    let config = config("");
    let project = Project::new();
    let pay = project.payload(&config, "claude", "invoices.pay", "nl");
    let paid = project.payload(&config, "claude", "invoices.paid", "nl");
    let base = key(&pay, "claude", "1", None);
    assert_eq!(base.len(), 64);
    assert_eq!(base, key(&pay, "claude", "1", None));
    assert_ne!(base, key(&paid, "claude", "1", None));
    assert_ne!(base, key(&pay, "gpt", "1", None));
    assert_ne!(base, key(&pay, "claude", "2", None));
    assert_ne!(key(&pay, "a", "bc", None), key(&pay, "ab", "c", None));
    let llm = Kind::Llm;
    let config = config_with_route();
    let jobs = vec![reef_engines::prepare(
        &project.subject("invoices.pay", &locale("nl")),
        &project.material(None),
        &config,
        &redactor(),
    )];
    let drafts = drafts(&config, &jobs);
    let [first, second] = drafts.as_slice() else {
        panic!("{drafts:?}");
    };
    assert_ne!(key(&pay, "claude", "1", Some(first)), base);
    assert_ne!(
        key(&pay, "claude", "1", Some(first)),
        key(&pay, "claude", "1", Some(second))
    );
    let _ = llm;
}

fn config_with_route() -> Config {
    config("[route]\nnl = [\"deepl\", \"human\"]\n")
}

/// Drafts, as a person is handed them: one that lacks the tags, and one
/// that has them.
fn drafts(config: &Config, jobs: &[reef_engines::Job]) -> Vec<Attempt> {
    ["Betaal nu", "Betaal <b>nu</b>"]
        .iter()
        .map(|text| {
            let deepl = Fixed(answer("deepl", text));
            let engines = BTreeMap::from([("deepl".to_owned(), deepl)]);
            let (human, cache) = (reef_engines::Human::default(), InMemory::default());
            let run = reef_engines::Run::new(&engines, &human, &cache, config);
            let _ = now(run.translate(jobs));
            human.take().remove(0).draft.expect("a draft")
        })
        .collect()
}

/// A translation API that always answers the same.
struct Fixed(Proposal);

impl Engine for Fixed {
    fn id(&self) -> &'static str {
        "deepl"
    }

    fn kind(&self) -> Kind {
        Kind::Mt
    }

    fn version(&self) -> String {
        "fixed".to_owned()
    }

    fn propose(&self, asks: &[Ask<'_>]) -> impl Future<Output = Proposed> + Send {
        std::future::ready(Proposed {
            answers: asks.iter().map(|_| Ok(self.0.clone())).collect(),
            spent: 12,
        })
    }
}

#[test]
fn what_is_kept_in_memory_is_found_again_and_nothing_else_is() {
    let cache = InMemory::default();
    assert!(cache.is_empty());
    assert_eq!(cache.len(), 0);
    now(cache.put("k", &answer("deepl", "Betaal")));
    assert_eq!(cache.len(), 1);
    assert_eq!(
        now(cache.get("k")).map(|found| found.texts),
        Some(vec![Said::new("", "Betaal")])
    );
    assert_eq!(now(cache.get("other")), None);
}

#[test]
fn a_file_of_lines_is_read_kept_to_and_added_to() {
    let text = "{\"key\":\"a\",\"engine\":\"deepl\",\"texts\":[{\"when\":\"\",\"text\":\"Betaal\"}]}\n\n\
                {\"key\":\"a\",\"engine\":\"claude\",\"texts\":[{\"when\":\"\",\"text\":\"Nu betalen\"}],\"confidence\":80}\n";
    let cache = Jsonl::read(text).expect("the cache reads");
    let found = now(cache.get("a")).expect("kept");
    assert_eq!(
        (found.engine.as_str(), found.confidence),
        ("claude", Some(80))
    );
    assert_eq!(cache.fresh(), "");
    now(cache.put("b", &answer("gpt", "Betaal \"nu\"")));
    assert_eq!(
        cache.fresh(),
        "{\"key\":\"b\",\"engine\":\"gpt\",\"texts\":[{\"when\":\"\",\"text\":\"Betaal \\\"nu\\\"\"}],\
         \"confidence\":90,\"note\":\"short\"}\n"
    );
    let again = Jsonl::read(&format!("{text}{}", cache.fresh())).expect("what was added reads");
    assert_eq!(
        now(again.get("b")).map(|found| found.note),
        Some(Some("short".to_owned()))
    );
}

#[test]
fn a_line_that_does_not_read_is_named_by_its_number() {
    let error = Jsonl::read("\n{\"key\":\"a\",\"engine\":\"deepl\",\"texts\":[],\"cost\":3}\n")
        .expect_err("an error");
    assert_eq!(error.line, 2);
    assert!(
        error
            .to_string()
            .starts_with("line 2: unknown field `cost`"),
        "{error}"
    );
    let error: &dyn std::error::Error = &CacheError {
        line: 1,
        what: "x".to_owned(),
    };
    assert_eq!(error.to_string(), "line 1: x");
}
