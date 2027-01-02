//! Chains: the memory first, each engine in turn, a retry with what was
//! wrong, review by the next, fallback, people, the cache and the budget.

use std::collections::VecDeque;
use std::future::ready;
use std::sync::Arc;

use reef_engines::{
    Done, Human, InMemory, Job, MEMORY, Outcome, Reserved, Run, Said, Spent, Tally, Uncounted,
    affordable, prepare,
};

use super::*;

/// A draft an engine was handed: its texts, and how many problems it had.
type Draft = Option<(Vec<Said>, usize)>;

/// An engine that answers what a test tells it to, and keeps what it was
/// asked: the drafts it was handed, with their problems.
pub(crate) struct Scripted {
    kind: Kind,
    answers: Mutex<VecDeque<Result<Proposal, EngineError>>>,
    asked: Mutex<Vec<Draft>>,
    /// What each call costs.
    spent: u64,
}

impl Scripted {
    pub(crate) fn new(kind: Kind, answers: Vec<Result<Proposal, EngineError>>) -> Self {
        Self {
            kind,
            answers: Mutex::new(answers.into()),
            asked: Mutex::new(Vec::new()),
            spent: 10,
        }
    }

    fn asked(&self) -> Vec<Draft> {
        self.asked.lock().unwrap().clone()
    }
}

impl Engine for Scripted {
    fn id(&self) -> &'static str {
        "scripted"
    }

    fn kind(&self) -> Kind {
        self.kind
    }

    fn version(&self) -> String {
        "1".to_owned()
    }

    /// The next answers, as far as there are any: a test that gives fewer
    /// than there are asks has an engine that leaves some out.
    fn propose(&self, asks: &[Ask<'_>]) -> impl Future<Output = Proposed> + Send {
        let mut answers = Vec::new();
        for ask in asks {
            let draft = ask
                .draft
                .map(|draft| (draft.proposal().texts.clone(), draft.problems().len()));
            self.asked.lock().unwrap().push(draft);
            let answer = self.answers.lock().unwrap().pop_front();
            answers.extend(answer);
        }
        std::future::ready(Proposed {
            answers,
            spent: self.spent,
        })
    }
}

pub(crate) fn proposal(engine: &str, texts: &[(&str, &str)]) -> Proposal {
    Proposal {
        engine: engine.to_owned(),
        texts: texts
            .iter()
            .map(|(when, text)| Said::new(when, text))
            .collect(),
        confidence: None,
        note: None,
    }
}

const PAY_OK: &[(&str, &str)] = &[("", "Betaal <b>nu</b>")];
const PAY_BROKEN: &[(&str, &str)] = &[("", "Betaal nu")];

/// The jobs for `keys` into Dutch, by the route `route`.
fn jobs(config: &Config, keys: &[&str], memory: Option<&Memory>) -> Vec<Job> {
    let project = Project::new();
    let nl = locale("nl");
    keys.iter()
        .map(|key| {
            prepare(
                &project.subject(key, &nl),
                &project.material(memory),
                config,
                &redactor(),
            )
        })
        .collect()
}

fn run(config: &Config, engines: &BTreeMap<String, Scripted>, jobs: &[Job]) -> (Vec<Done>, Human) {
    let (human, cache) = (Human::default(), InMemory::default());
    let done = now(Run::new(engines, &human, &cache, config).translate(jobs));
    (done, human)
}

fn translated(done: &Done) -> (&str, Vec<Said>) {
    match &done.outcome {
        Outcome::Translated(translation) => (translation.engine(), translation.texts().to_vec()),
        other => panic!("not translated: {other:?}"),
    }
}

fn routed(route: &str) -> Config {
    config(&format!("[route]\nnl = {route}\n"))
}

#[test]
fn a_model_is_asked_once_more_with_what_was_wrong() {
    let config = routed("\"claude\"");
    let claude = Scripted::new(
        Kind::Llm,
        vec![
            Ok(proposal("claude", PAY_BROKEN)),
            Ok(proposal("claude", PAY_OK)),
        ],
    );
    let engines = BTreeMap::from([("claude".to_owned(), claude)]);
    let (done, _) = run(&config, &engines, &jobs(&config, &["invoices.pay"], None));
    assert_eq!(
        translated(&done[0]),
        ("claude", vec![Said::new("", "Betaal <b>nu</b>")])
    );
    let asked = engines["claude"].asked();
    assert_eq!(asked, [None, Some((vec![Said::new("", "Betaal nu")], 2))]);
}

#[test]
fn what_fails_twice_is_a_check_failure_and_never_a_translation() {
    let config = routed("\"claude\"");
    let claude = Scripted::new(
        Kind::Llm,
        vec![
            Ok(proposal("claude", PAY_BROKEN)),
            Ok(proposal("claude", PAY_BROKEN)),
        ],
    );
    let engines = BTreeMap::from([("claude".to_owned(), claude)]);
    let (done, _) = run(&config, &engines, &jobs(&config, &["invoices.pay"], None));
    let Outcome::Failed { problems, proposal } = &done[0].outcome else {
        panic!("{done:?}");
    };
    let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        problems,
        ["`<b>` is missing (markup)", "`</b>` is missing (markup)"]
    );
    assert_eq!(
        proposal.as_ref().map(|proposal| proposal.texts.clone()),
        Some(vec![Said::new("", "Betaal nu")])
    );
}

#[test]
fn a_translation_api_proposes_and_a_model_reviews_and_repairs() {
    let config = routed("[\"deepl\", \"claude\"]");
    let deepl = Scripted::new(
        Kind::Mt,
        vec![
            Ok(proposal("deepl", PAY_BROKEN)),
            Ok(proposal("deepl", &[("", "Betaald op :date")])),
        ],
    );
    let claude = Scripted::new(
        Kind::Llm,
        vec![
            Ok(proposal("claude", PAY_OK)),
            Ok(proposal("claude", &[("", "Betaald op :date")])),
        ],
    );
    let engines = BTreeMap::from([("deepl".to_owned(), deepl), ("claude".to_owned(), claude)]);
    let (done, _) = run(
        &config,
        &engines,
        &jobs(&config, &["invoices.pay", "invoices.paid"], None),
    );
    assert_eq!(translated(&done[0]).0, "claude");
    assert_eq!(translated(&done[1]).0, "claude");
    let asked = engines["claude"].asked();
    assert_eq!(
        asked,
        [
            Some((vec![Said::new("", "Betaal nu")], 2)),
            Some((vec![Said::new("", "Betaald op :date")], 0)),
        ]
    );
}

#[test]
fn a_translation_api_is_not_asked_after_a_proposal_that_passes() {
    let config = routed("[\"claude\", \"deepl\"]");
    let claude = Scripted::new(Kind::Llm, vec![Ok(proposal("claude", PAY_OK))]);
    let deepl = Scripted::new(Kind::Mt, vec![]);
    let engines = BTreeMap::from([("deepl".to_owned(), deepl), ("claude".to_owned(), claude)]);
    let (done, _) = run(&config, &engines, &jobs(&config, &["invoices.pay"], None));
    assert_eq!(translated(&done[0]).0, "claude");
    assert_eq!(engines["deepl"].asked(), []);
}

#[test]
fn an_engine_that_errs_is_passed_over_and_the_next_proposes_afresh() {
    let config = routed("[\"claude\", \"gpt\", \"deepl\"]");
    let claude = Scripted::new(Kind::Llm, vec![Err(EngineError::Refused("no".to_owned()))]);
    let deepl = Scripted::new(Kind::Mt, vec![Ok(proposal("deepl", PAY_OK))]);
    let engines = BTreeMap::from([("deepl".to_owned(), deepl), ("claude".to_owned(), claude)]);
    let (done, _) = run(&config, &engines, &jobs(&config, &["invoices.pay"], None));
    assert_eq!(translated(&done[0]).0, "deepl");
    assert_eq!(
        done[0].errors,
        [
            ("claude".to_owned(), EngineError::Refused("no".to_owned())),
            (
                "gpt".to_owned(),
                EngineError::Unready("it could not be set up".to_owned())
            ),
        ]
    );
    assert_eq!(engines["deepl"].asked(), [None]);
}

#[test]
fn a_person_is_asked_with_the_last_proposal_to_start_from() {
    let config = routed("[\"deepl\", \"human\"]");
    let deepl = Scripted::new(Kind::Mt, vec![Ok(proposal("deepl", PAY_BROKEN))]);
    let engines = BTreeMap::from([("deepl".to_owned(), deepl)]);
    let (done, human) = run(&config, &engines, &jobs(&config, &["invoices.pay"], None));
    let Outcome::Queued(Some(attempt)) = &done[0].outcome else {
        panic!("{done:?}");
    };
    assert!(!attempt.passes());
    let wanted = human.take();
    assert_eq!(wanted.len(), 1);
    assert_eq!(wanted[0].draft.as_ref(), Some(attempt));
    assert_eq!(human.wanted(), []);
    // What the person is asked with is what a person is shown, and a route
    // that asks nobody shows nothing.
    let prepared = jobs(&config, &["invoices.pay"], None);
    assert_eq!(prepared[0].shown(), Some(&wanted[0].payload));
    let alone = routed("\"deepl\"");
    assert_eq!(jobs(&alone, &["invoices.pay"], None)[0].shown(), None);
}

#[test]
fn a_message_that_lost_something_to_the_redactor_goes_to_no_engine() {
    let config = routed("[\"claude\", \"human\"]");
    let engines = BTreeMap::from([("claude".to_owned(), Scripted::new(Kind::Llm, vec![]))]);
    let (done, human) = run(&config, &engines, &jobs(&config, &["invoices.debug"], None));
    assert_eq!(done[0].outcome, Outcome::Queued(None));
    assert_eq!(
        done[0].errors,
        [("claude".to_owned(), EngineError::Withheld)]
    );
    assert_eq!(human.wanted().len(), 1);
    let alone = routed("\"claude\"");
    let (done, _) = run(&alone, &engines, &jobs(&alone, &["invoices.debug"], None));
    assert_eq!(
        done[0].outcome,
        Outcome::Failed {
            problems: vec![],
            proposal: None
        }
    );
}

#[test]
fn a_message_over_what_a_request_may_carry_is_not_sent() {
    let config =
        config("[route]\nnl = \"claude\"\n[context.engine.claude]\nrequest = { tokens = 5 }\n");
    let engines = BTreeMap::from([("claude".to_owned(), Scripted::new(Kind::Llm, vec![]))]);
    let (done, _) = run(&config, &engines, &jobs(&config, &["invoices.pay"], None));
    assert!(
        matches!(done[0].errors[0].1, EngineError::OverBudget { most: 5, .. }),
        "{done:?}"
    );
}

#[test]
fn the_memory_answers_what_it_has_translated_before_and_nothing_is_asked() {
    let memory = Memory::read(
        locale("en"),
        locale("nl"),
        "en-nl.jsonl",
        "{\"source\":\"Pay <b>now</b>\",\"target\":\"Betaal <b>nu</b>\",\"origin\":\"human\",\"at\":\"2026-12-01T10:00:00Z\"}\n\
         {\"source\":\"Paid on :date\",\"target\":\"Betaald\",\"origin\":\"human\",\"at\":\"2026-12-01T10:00:00Z\"}\n",
    )
    .expect("the memory");
    let config = routed("[\"tm-exact\", \"claude\"]");
    let claude = Scripted::new(
        Kind::Llm,
        vec![Ok(proposal("claude", &[("", "Betaald op :date")]))],
    );
    let engines = BTreeMap::from([("claude".to_owned(), claude)]);
    let jobs = jobs(
        &config,
        &["invoices.pay", "invoices.paid", "invoices.title"],
        Some(&memory),
    );
    let (done, _) = run(&config, &engines, &jobs[..2]);
    assert_eq!(
        translated(&done[0]),
        (MEMORY, vec![Said::new("", "Betaal <b>nu</b>")])
    );
    assert_eq!(
        translated(&done[1]).0,
        "claude",
        "what the memory has fails the checks"
    );
    assert_eq!(engines["claude"].asked().len(), 1);
    assert_eq!(jobs[0].message().message.texts.len(), 1);
}

/// A memory of English and Dutch that knows each of `units`: a source, its
/// translation and the key it was translated for, where it has one.
fn remembering(units: &[(&str, &str, Option<&str>)]) -> Memory {
    let line = |(source, target, key): &(&str, &str, Option<&str>)| {
        let key = key.map_or_else(String::new, |key| format!("\"key\":\"{key}\","));
        format!(
            "{{\"source\":\"{source}\",\"target\":\"{target}\",{key}\"origin\":\"human\",\
             \"at\":\"2026-12-01T10:00:00Z\"}}\n"
        )
    };
    let text: String = units.iter().map(line).collect();
    Memory::read(locale("en"), locale("nl"), "en-nl.jsonl", &text).expect("the memory")
}

#[test]
fn the_memory_answers_a_key_with_its_own_translation() {
    let config = routed("[\"tm-exact\"]");
    let own = Some("invoices.title");
    let answered = |units: &[(&str, &str, Option<&str>)]| {
        let memory = remembering(units);
        let jobs = jobs(&config, &["invoices.title"], Some(&memory));
        let (done, _) = run(&config, &BTreeMap::new(), &jobs);
        match &done[0].outcome {
            Outcome::Translated(translation) => Some(translation.texts()[0].text.clone()),
            _ => None,
        }
    };
    let (menu, bills) = (Some("menu.invoices"), Some("bills.title"));
    assert_eq!(
        answered(&[
            ("Invoices", "Factuurlijst", menu),
            ("Invoices", "Facturen", own),
        ]),
        Some("Facturen".to_owned())
    );
    // Of no key of its own, only what every other says alike is certain.
    assert_eq!(
        answered(&[
            ("Invoices", "Factuurlijst", menu),
            ("Invoices", "Facturen", bills),
        ]),
        None
    );
    assert_eq!(
        answered(&[
            ("Invoices", "Facturen", menu),
            ("Invoices", "Facturen", bills),
        ]),
        Some("Facturen".to_owned())
    );
}

#[test]
fn every_condition_of_a_remembered_translation_is_read_back() {
    let variant = |when: Vec<When>, text: &str| Variant {
        when,
        text: text.to_owned(),
    };
    let message = Message {
        syntax: Syntax::Plain,
        variants: vec![
            variant(
                vec![When::Count {
                    from: Some(0),
                    to: Some(0),
                }],
                "No places",
            ),
            variant(vec![When::Plural("one".to_owned())], "One place"),
            variant(
                vec![When::Count {
                    from: Some(2),
                    to: None,
                }],
                "Places",
            ),
            variant(vec![When::Plural("other".to_owned())], "Some places"),
            variant(
                vec![
                    When::Ordinal("other".to_owned()),
                    When::Is {
                        what: "device".to_owned(),
                        value: "mac".to_owned(),
                    },
                ],
                "Nth place on a Mac",
            ),
        ],
    };
    let memory = Memory::read(
        locale("en"),
        locale("nl"),
        "en-nl.jsonl",
        "{\"source\":{\"=0\":\"No places\",\"one\":\"One place\",\"2..*\":\"Places\",\"other\":\"Some places\",\
         \"ordinal:other&is:device=mac\":\"Nth place on a Mac\"},\
         \"target\":{\"=0\":\"Geen plekken\",\"one\":\"Een plek\",\"2..*\":\"Plekken\",\"other\":\"Wat plekken\",\
         \"ordinal:other&is:device=mac\":\"Ne plek op een Mac\"},\
         \"origin\":\"human\",\"at\":\"2026-12-01T10:00:00Z\"}\n",
    )
    .expect("the memory");
    let catalog = Catalog {
        path: "a.php".to_owned(),
        locale: locale("en"),
        namespace: None,
        entries: vec![entry("places", message, None)],
    };
    let nl = locale("nl");
    let subject = Subject {
        catalog: &catalog,
        format: FormatId::LaravelPhp,
        entry: &catalog.entries[0],
        target: &nl,
        translations: None,
        max_length: None,
    };
    let config = routed("[\"tm-exact\", \"human\"]");
    let material = Material {
        memory: Some(&memory),
        ..Material::default()
    };
    let job = prepare(&subject, &material, &config, &redactor());
    let (done, _) = run(&config, &BTreeMap::new(), &[job]);
    let (_, texts) = translated(&done[0]);
    let whens: Vec<&str> = texts.iter().map(|said| said.when.as_str()).collect();
    assert_eq!(
        whens,
        ["=0", "one", "other", "2..*", "ordinal:other&device=mac"]
    );
}

#[test]
fn a_run_stops_cleanly_when_its_budget_is_spent() {
    let config = config("[route]\nnl = \"claude\"\n[context.budget]\ntokens = 120\n");
    let claude = Scripted::new(Kind::Llm, vec![Ok(proposal("claude", PAY_OK))]);
    let engines = BTreeMap::from([("claude".to_owned(), claude)]);
    let (human, cache) = (Human::default(), InMemory::default());
    let run = Run::new(&engines, &human, &cache, &config);
    let done = now(run.translate(&jobs(&config, &["invoices.pay", "invoices.count"], None)));
    assert_eq!(translated(&done[0]).0, "claude");
    assert_eq!(done[1].outcome, Outcome::Stopped);
    assert_eq!(run.spent(), 10, "what it came to, and not the estimate");
}

#[test]
fn nothing_is_paid_for_twice() {
    let config = routed("[\"deepl\"]");
    let deepl = Scripted::new(Kind::Mt, vec![Ok(proposal("deepl", PAY_OK))]);
    let engines = BTreeMap::from([("deepl".to_owned(), deepl)]);
    let (human, cache) = (Human::default(), InMemory::default());
    let jobs = jobs(&config, &["invoices.pay"], None);
    for _ in 0..2 {
        let run = Run::new(&engines, &human, &cache, &config);
        let done = now(run.translate(&jobs));
        assert_eq!(translated(&done[0]).0, "deepl");
    }
    assert_eq!(engines["deepl"].asked().len(), 1);
    assert_eq!(cache.len(), 1);
    assert!(!cache.is_empty());
}

#[test]
fn a_chain_on_the_wire_proposes_with_deepl_and_repairs_with_claude_in_one_request() {
    let project = Project::new();
    let config = routed("[\"deepl\", \"claude\"]");
    let wire = Wire::new(include_str!("../cassettes/chain.json"));
    let engines = engines(&config, &wire);
    let nl = locale("nl");
    let jobs: Vec<Job> = ["invoices.pay", "invoices.paid"]
        .iter()
        .map(|key| {
            prepare(
                &project.subject(key, &nl),
                &project.material(None),
                &config,
                &redactor(),
            )
        })
        .collect();
    let (human, cache) = (Human::default(), InMemory::default());
    let run = Run::new(&engines, &human, &cache, &config);
    let done = now(run.translate(&jobs));
    assert_eq!(
        translated(&done[0]),
        ("claude", vec![Said::new("", "Betaal <b>nu</b>")])
    );
    assert_eq!(
        translated(&done[1]),
        ("claude", vec![Said::new("", "Betaald op :date")])
    );
    // Claude's 760, as Anthropic counted them, and DeepL's 21, estimated
    // from what was sent.
    assert_eq!(run.spent(), 781);
    wire.finish();
    let review = &wire.bodies()[2];
    assert!(review.contains("`</b>` is missing (markup)"), "{review}");
    assert!(review.contains("password=[REDACTED]"));
}

#[test]
fn people_are_asked_through_the_queue_and_answer_later() {
    let human = Human::default();
    assert_eq!(
        (human.id(), human.kind(), human.version()),
        ("human", Kind::Human, "human".to_owned())
    );
    let payload = Project::new().payload(&config(""), "claude", "invoices.title", "nl");
    let answered = now(human.propose(&[Ask {
        payload: &payload,
        draft: None,
    }]))
    .answers;
    assert_eq!(answered, [Err(EngineError::Queued)]);
    assert_eq!(human.wanted()[0].payload, payload);
}

/// What Ollama answers: the Dutch of `invoices.count`.
const COUNT_IN_DUTCH: &str = r#"{"version": 1, "exchanges": [{
    "request": { "method": "POST", "url": "http://localhost:11434/v1/chat/completions",
        "headers": [], "body": { "text": ["[REDACTED]"] } },
    "response": { "status": 200, "headers": [], "body": { "text": [
        "{\"choices\": [{\"message\": {\"content\": ",
        "\"{\\\"translations\\\": [{\\\"id\\\": \\\"1\\\", \\\"texts\\\": [",
        "{\\\"when\\\": \\\"one\\\", \\\"text\\\": \\\"Je hebt :count factuur\\\"}, ",
        "{\\\"when\\\": \\\"other\\\", \\\"text\\\": \\\"Je hebt :count facturen\\\"}], ",
        "\\\"confidence\\\": 1, \\\"note\\\": \\\"\\\"}]}\"",
        "}, \"finish_reason\": \"stop\"}]}"
    ] } } }] }"#;

#[test]
fn a_model_is_shown_each_text_of_a_draft_by_its_condition() {
    let config = routed("[\"deepl\", \"human\"]");
    // What an engine answered may come from the cache, a file anyone can
    // write in, so a credential in it is taken out before it is sent.
    let planted = format!("Je hebt facturen, {KNOWN}");
    let texts = [
        ("one", "Je hebt :count factuur"),
        ("other", planted.as_str()),
    ];
    let deepl = Scripted::new(Kind::Mt, vec![Ok(proposal("deepl", &texts))]);
    let engines = BTreeMap::from([("deepl".to_owned(), deepl)]);
    let (_, human) = run(&config, &engines, &jobs(&config, &["invoices.count"], None));
    let draft = human.take().remove(0).draft.expect("a draft");
    let wire = Wire::new(COUNT_IN_DUTCH);
    let engines = super::engines(&config, &wire);
    let payload = Project::new().payload(&config, "ollama", "invoices.count", "nl");
    let asks = [Ask {
        payload: &payload,
        draft: Some(&draft),
    }];
    let answered = now(engines["ollama"].propose(&asks)).answers;
    assert!(answered[0].is_ok(), "{answered:?}");
    let body = &wire.bodies()[0];
    assert!(body.contains("[one] Je hebt :count factuur"), "{body}");
    assert!(
        body.contains("[other] Je hebt facturen, [REDACTED"),
        "{body}"
    );
    assert!(draft.proposal().texts[1].text.contains(KNOWN));
    assert!(body.contains("`:count` is missing"), "{body}");
    wire.finish();
}

#[test]
fn what_the_memory_has_is_held_to_the_checks_of_this_message() {
    let memory = Memory::read(
        locale("en"),
        locale("nl"),
        "en-nl.jsonl",
        "{\"source\":\"Invoices\",\"target\":\"Facturen\",\"origin\":\"human\",\"at\":\"2026-12-01T10:00:00Z\"}\n",
    )
    .expect("the memory");
    let project = Project::new();
    let nl = locale("nl");
    // The button has room for five characters.
    let subject = Subject {
        max_length: Some(5),
        ..project.subject("invoices.title", &nl)
    };
    let route = "[route]\nnl = [\"tm-exact\", \"claude\"]\n";
    for (more, engine) in [("", MEMORY), ("[checks]\nlength = \"error\"\n", "claude")] {
        let config = config(&format!("{route}{more}"));
        let claude = Scripted::new(Kind::Llm, vec![Ok(proposal("claude", &[("", "Fact.")]))]);
        let engines = BTreeMap::from([("claude".to_owned(), claude)]);
        let job = prepare(
            &subject,
            &project.material(Some(&memory)),
            &config,
            &redactor(),
        );
        let (done, _) = run(&config, &engines, &[job]);
        assert_eq!(translated(&done[0]).0, engine, "{more}");
        if let Outcome::Translated(translation) = &done[0].outcome {
            let warned = translation.warnings().len();
            assert_eq!(
                warned,
                usize::from(engine == MEMORY),
                "a warning goes with it"
            );
        }
    }
}

#[test]
fn an_engine_that_leaves_a_message_out_is_passed_over_for_it_and_not_asked_again() {
    let config = routed("\"claude\"");
    let claude = Scripted::new(Kind::Llm, vec![Ok(proposal("claude", PAY_OK))]);
    let engines = BTreeMap::from([("claude".to_owned(), claude)]);
    let jobs = jobs(&config, &["invoices.pay", "invoices.paid"], None);
    let (done, _) = run(&config, &engines, &jobs);
    assert_eq!(translated(&done[0]).0, "claude");
    assert_eq!(
        done[1].errors,
        [(
            "claude".to_owned(),
            EngineError::Malformed("the engine left this message out".to_owned())
        )]
    );
    assert!(matches!(done[1].outcome, Outcome::Failed { .. }));
    assert_eq!(engines["claude"].asked().len(), 2);
}

#[test]
fn the_same_message_twice_is_asked_for_once() {
    let config = routed("\"claude\"");
    let claude = Scripted::new(
        Kind::Llm,
        vec![
            Ok(proposal("claude", PAY_BROKEN)),
            Ok(proposal("claude", PAY_OK)),
        ],
    );
    let engines = BTreeMap::from([("claude".to_owned(), claude)]);
    let jobs = jobs(&config, &["invoices.pay", "invoices.pay"], None);
    let (done, _) = run(&config, &engines, &jobs);
    for done in &done {
        assert_eq!(translated(done).1, [Said::new("", "Betaal <b>nu</b>")]);
    }
    assert_eq!(engines["claude"].asked().len(), 2, "once, and once more");
}

#[test]
fn what_an_engine_declined_is_counted_as_what_it_cost() {
    let config = routed("\"claude\"");
    let refused = Err(EngineError::Refused("no".to_owned()));
    let claude = Scripted {
        spent: 4321,
        ..Scripted::new(Kind::Llm, vec![refused])
    };
    let engines = BTreeMap::from([("claude".to_owned(), claude)]);
    let (human, cache) = (Human::default(), InMemory::default());
    let run = Run::new(&engines, &human, &cache, &config);
    let done = now(run.translate(&jobs(&config, &["invoices.pay"], None)));
    assert!(matches!(done[0].outcome, Outcome::Failed { .. }));
    assert_eq!(run.spent(), 4321);
    assert!(cache.is_empty(), "an error is never kept");
}

#[test]
fn a_draft_is_weighed_with_the_message_it_is_for() {
    let config = routed("[\"deepl\", \"human\"]");
    let deepl = Scripted::new(Kind::Mt, vec![Ok(proposal("deepl", PAY_BROKEN))]);
    let engines = BTreeMap::from([("deepl".to_owned(), deepl)]);
    let (_, human) = run(&config, &engines, &jobs(&config, &["invoices.pay"], None));
    let draft = human.take().remove(0).draft.expect("a draft");
    let mut payload = Project::new().payload(&config, "ollama", "invoices.pay", "nl");
    payload.fit.request = reef_config::PerRequest::Tokens(payload.fit.size * 2);
    let fresh = Ask {
        payload: &payload,
        draft: None,
    };
    let repair = Ask {
        draft: Some(&draft),
        ..fresh
    };
    assert_eq!(super::llm::requests(&config, 10, &[fresh, fresh]), 1);
    assert_eq!(super::llm::requests(&config, 10, &[fresh, repair]), 2);
}

#[test]
fn the_memory_is_only_believed_where_it_knows_exactly_this_message() {
    let line = |source: &str, target: &str, origin: &str| {
        format!(
            "{{\"source\":\"{source}\",\"target\":\"{target}\",\"origin\":\"{origin}\",\"at\":\"2026-12-01T10:00:00Z\"}}\n"
        )
    };
    // The title is nearly the one it knows. The other it knows twice, and
    // what a person made of it has lost the date: that is no reason to take
    // what an engine once made of it unseen.
    let known = line("Invoice", "Factuur", "human")
        + &line("Paid on :date", "Betaald", "human")
        + &line("Paid on :date", "Voldaan op :date", "engine:deepl");
    let memory = Memory::read(locale("en"), locale("nl"), "en-nl.jsonl", &known);
    let memory = memory.expect("the memory");
    let config = routed("[\"tm-exact\", \"claude\"]");
    let answers = vec![
        Ok(proposal("claude", &[("", "Facturen")])),
        Ok(proposal("claude", &[("", "Betaald op :date")])),
    ];
    let engines = BTreeMap::from([("claude".to_owned(), Scripted::new(Kind::Llm, answers))]);
    let keys = ["invoices.title", "invoices.paid"];
    let (done, _) = run(&config, &engines, &jobs(&config, &keys, Some(&memory)));
    assert_eq!(
        translated(&done[0]),
        ("claude", vec![Said::new("", "Facturen")])
    );
    assert_eq!(
        translated(&done[1]),
        ("claude", vec![Said::new("", "Betaald op :date")])
    );
}

#[test]
fn a_run_asks_up_to_exactly_its_budget() {
    let routed = |budget: u64| {
        config(&format!(
            "[route]\nnl = \"claude\"\n[context.budget]\ntokens = {budget}\n"
        ))
    };
    // What a model answers that is wrong, and then, where the budget has
    // room to ask it again, what is right. The first is free.
    let outcome = |budget: u64| {
        let claude = Scripted {
            spent: 0,
            ..Scripted::new(
                Kind::Llm,
                vec![
                    Ok(proposal("claude", PAY_BROKEN)),
                    Ok(proposal("claude", PAY_OK)),
                ],
            )
        };
        let config = routed(budget);
        let engines = BTreeMap::from([("claude".to_owned(), claude)]);
        let (done, _) = run(&config, &engines, &jobs(&config, &["invoices.pay"], None));
        (engines["claude"].asked().len(), done[0].outcome.clone())
    };
    let tokens = |text: &str| u64::from(reef_context::tokens(text));
    let payload = Project::new().payload(&routed(1), "claude", "invoices.pay", "nl");
    // The payload, and an answer about as long as the message.
    let fresh = u64::from(payload.fit.size) + tokens("Pay <b>now</b>");
    assert_eq!(outcome(fresh - 1), (0, Outcome::Stopped));
    assert_eq!(outcome(fresh), (1, Outcome::Stopped));
    // Asked again, it is sent its draft too, and what is wrong with it.
    let wrong = ["`<b>` is missing (markup)", "`</b>` is missing (markup)"];
    let again = fresh + tokens("Betaal nu") + wrong.map(tokens).iter().sum::<u64>();
    assert_eq!(outcome(again - 1), (1, Outcome::Stopped));
    let (asked, last) = outcome(again);
    assert_eq!(asked, 2);
    assert!(matches!(last, Outcome::Translated(_)), "{last:?}");
}

#[test]
fn an_engine_chosen_as_a_host_runs_is_asked_as_any_other() {
    let config = routed("\"deepl\"");
    let deepl = Scripted::new(Kind::Mt, vec![Ok(proposal("deepl", PAY_OK))]);
    let chosen: Box<dyn reef_engines::DynEngine + Send> = Box::new(deepl);
    assert_eq!(
        (chosen.id(), chosen.kind(), chosen.version()),
        ("scripted", Kind::Mt, "1".to_owned())
    );
    let engines = BTreeMap::from([("deepl".to_owned(), chosen)]);
    let (human, cache) = (Human::default(), InMemory::default());
    let jobs = jobs(&config, &["invoices.pay"], None);
    let done = now(Run::new(&engines, &human, &cache, &config).translate(&jobs));
    let Outcome::Translated(translation) = &done[0].outcome else {
        panic!("{done:?}");
    };
    assert_eq!(translation.engine(), "deepl");
}

#[test]
fn runs_that_count_in_one_place_are_held_to_one_budget() {
    let config = config("[route]\nnl = \"claude\"\n[context.budget]\ntokens = 120\n");
    let answers = vec![
        Ok(proposal("claude", PAY_OK)),
        Ok(proposal("claude", PAY_OK)),
    ];
    let engines = BTreeMap::from([("claude".to_owned(), Scripted::new(Kind::Llm, answers))]);
    let (human, cache, spent) = (Human::default(), InMemory::default(), Spent::default());
    let first = Run::new(&engines, &human, &cache, &config).counting(&spent);
    let done = now(first.translate(&jobs(&config, &["invoices.pay"], None)));
    assert_eq!(translated(&done[0]).0, "claude");
    assert_eq!((first.spent(), spent.tokens()), (10, 10));
    // The next run starts from what the first spent, and cannot afford one.
    let next = Run::new(&engines, &human, &cache, &config).counting(&spent);
    let done = now(next.translate(&jobs(&config, &["invoices.count"], None)));
    assert_eq!(done[0].outcome, Outcome::Stopped);
    assert_eq!(spent.tokens(), 10);
}

/// A count other processes share, which takes nothing where it is `away`.
#[derive(Clone, Default)]
struct Shared {
    tokens: Arc<Mutex<u64>>,
    away: bool,
}

impl Tally for Shared {
    fn total(&self) -> impl Future<Output = Result<u64, Uncounted>> + Send {
        ready(Ok(*self.tokens.lock().unwrap()))
    }

    fn reserve(
        &self,
        costs: &[u64],
        most: u64,
    ) -> impl Future<Output = Result<Reserved, Uncounted>> + Send {
        if self.away {
            return ready(Err(Uncounted));
        }
        let mut tokens = self.tokens.lock().unwrap();
        let (may, total) = affordable(costs, *tokens, most);
        *tokens = total;
        let over = "now".to_owned();
        ready(Ok(Reserved { may, over }))
    }

    fn settle(
        &self,
        over: &str,
        reserved: u64,
        spent: u64,
    ) -> impl Future<Output = Result<(), Uncounted>> + Send {
        assert_eq!(over, "now");
        let mut tokens = self.tokens.lock().unwrap();
        *tokens = *tokens - reserved + spent;
        ready(Ok(()))
    }
}

#[test]
fn a_budget_others_share_is_counted_where_they_count_it() {
    let run = |shared: &Shared, budget: &str| {
        let config = config(&format!("[route]\nnl = \"claude\"\n{budget}"));
        let answers = vec![Ok(proposal("claude", PAY_OK))];
        let engines = BTreeMap::from([("claude".to_owned(), Scripted::new(Kind::Llm, answers))]);
        let (human, cache) = (Human::default(), InMemory::default());
        let spent = Spent::kept(shared.clone());
        let run = Run::new(&engines, &human, &cache, &config).counting(&spent);
        let done = now(run.translate(&jobs(&config, &["invoices.pay"], None)));
        let (tokens, reached) = (run.spent(), now(spent.reached(10)));
        assert!(format!("{spent:?}").contains(&format!("here: {tokens}")));
        (done[0].outcome == Outcome::Stopped, tokens, reached)
    };
    let budget = "[context.budget]\ntokens = 120\nper = \"month\"\n";
    let shared = Shared::default();
    assert_eq!(run(&shared, budget), (false, 10, Ok(true)));
    assert_eq!(*shared.tokens.lock().unwrap(), 10);
    // What others spent leaves nothing for this one.
    *shared.tokens.lock().unwrap() = 115;
    assert_eq!(run(&shared, budget), (true, 0, Ok(true)));
    assert_eq!(*shared.tokens.lock().unwrap(), 115);
    // Without a budget nothing is counted there.
    assert_eq!(run(&shared, ""), (false, 10, Ok(true)));
    assert_eq!(*shared.tokens.lock().unwrap(), 115);
    // Where nobody knows what is left, nothing is spent.
    let away = Shared {
        away: true,
        ..Shared::default()
    };
    assert_eq!(run(&away, budget), (true, 0, Ok(false)));
    assert_eq!(
        Uncounted.to_string(),
        "what the engines spent could not be counted"
    );
}

#[test]
fn each_cost_is_afforded_in_its_turn() {
    assert_eq!(
        affordable(&[60, 50, 40], 0, 100),
        (vec![true, false, true], 100)
    );
    assert_eq!(affordable(&[], 7, 5), (vec![], 7));
}
