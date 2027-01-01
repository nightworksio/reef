//! Chains: who is asked for a translation of a message, in turn, and what
//! comes of it.
//!
//! A route (`[route]` in `reef.toml`) names a chain per locale, such as
//! `["tm-exact", "deepl", "claude", "human"]`. [`prepare`] reads it for one
//! message: the memory is looked in at once, and a payload is assembled for
//! each engine by its own plan, before anything is sent. [`Run::translate`]
//! then goes through the chains of many messages together, asking each
//! engine for all the messages that are at it in one call, so a language
//! model gets them in batches.
//!
//! - `tm-exact`: where the memory has the same source translated before,
//!   and that translation passes the checks, it is the translation and
//!   nothing else is asked. The one of the same key comes first; without one,
//!   it answers only where every key with that source is translated alike.
//! - An engine proposes. The first does so afresh; a language model after it
//!   reviews and repairs what the one before proposed, with what the checks
//!   found wrong with it. A translation API cannot review, so it is passed
//!   over when there is a proposal that passes, and proposes afresh when
//!   there is none.
//! - A language model whose proposal fails the checks is asked once more,
//!   with what was wrong. What fails after that goes on to the next engine,
//!   and is a check failure at the end of the chain: never written as if it
//!   were fine.
//! - An engine that errs, declines, is over a request's budget or has no
//!   key is passed over: the next one is asked.
//! - `human` puts the message in the editor's queue, with the last proposal
//!   to start from, and ends the chain.
//! - What an engine proposed passes the redactor before another engine is
//!   sent it: it may come from the cache, which is a file.
//! - Nothing whose message lost something to the redactor is sent out: a
//!   translation of what is left would lack it. A person can still be asked.
//!
//! Every answer is looked for in the [`Cache`] first, and kept there after,
//! and messages that would be asked the same are asked once. The run stops
//! asking when its token budget (`[context] budget`) is spent: each request
//! is reserved for at an estimate, and then counted as what it cost, whatever
//! came of it.

use std::collections::BTreeMap;
use std::slice;
use std::sync::{Arc, Mutex, PoisonError};

use lunarlight_redact::Redactor;
use reef_checks::{Guides, written};
use reef_config::{Checks, Config, ContextPreset, PerRequest, Proposer};
use reef_context::{Audience, Material, Payload, Plan, Subject, assemble};
use reef_formats::Library;
use reef_memory::{Glossary, StyleGuide};
use reef_model::ContextLevel;

use crate::cache::{self, Cache};
use crate::error::EngineError;
use crate::human::Human;
use crate::port::{Ask, Engine, Kind, Proposed};
use crate::proposal::{Attempt, Proposal, Said};
use crate::validate::{Problem, Translation, translation, validate_by};

/// The id a translation from the memory goes by.
pub const MEMORY: &str = "tm-exact";

/// One message, ready to be translated: what each engine of its route will
/// be sent.
#[derive(Debug, Clone)]
pub struct Job {
    steps: Vec<Step>,
    remembered: Option<Proposal>,
    base: Payload,
    /// What the project asks of every translation into the language.
    asks: Asks,
    /// What the library that shows its message asks of a translation.
    library: Option<Library>,
    /// What an engine proposed passes it before the next one is sent it.
    redactor: Redactor,
}

/// The glossary and the style guide every proposal for a language is held to,
/// shared by the jobs of it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Asks {
    glossary: Option<Arc<Glossary>>,
    style: Option<Arc<StyleGuide>>,
}

impl Asks {
    /// Those of `material`.
    pub(crate) fn of(material: &Material<'_>) -> Self {
        Self {
            glossary: material.glossary.cloned().map(Arc::new),
            style: material.style.cloned().map(Arc::new),
        }
    }

    fn guides(&self) -> Guides<'_> {
        Guides {
            glossary: self.glossary.as_deref(),
            style: self.style.as_deref(),
        }
    }
}

#[derive(Debug, Clone)]
enum Step {
    Engine { id: String, payload: Payload },
    Human { payload: Payload },
}

impl Job {
    /// The same job, each proposal for it held to what `library` asks too.
    pub(crate) fn shown_by(mut self, library: Option<Library>) -> Self {
        self.library = library;
        self
    }

    /// What is wrong with `texts` as a translation of its message, as
    /// `checks` make it.
    fn problems(&self, texts: &[Said], checks: &Checks) -> Vec<Problem> {
        let library = self.library.as_ref();
        validate_by(&self.base, library, texts, self.asks.guides(), checks)
    }

    /// The message as every proposal for it is checked: its texts,
    /// placeholders, the plural categories of the target language and its
    /// limit on length, whatever context the engines were given.
    #[must_use]
    pub fn message(&self) -> &Payload {
        &self.base
    }

    /// What a person is shown of the message: the context assembled for
    /// the person its route asks, at the level of its language, as the
    /// editor shows it beside the message. Nothing where its route asks no
    /// person; [`Asked`](crate::project::Asked)'s engine `human` makes one
    /// that does.
    #[must_use]
    pub fn shown(&self) -> Option<&Payload> {
        self.steps.iter().find_map(|step| match step {
            Step::Human { payload } => Some(payload),
            Step::Engine { .. } => None,
        })
    }
}

impl Step {
    fn payload(&self) -> &Payload {
        match self {
            Self::Engine { payload, .. } | Self::Human { payload } => payload,
        }
    }
}

/// The job for `subject`, by the route `config` gives its target language:
/// the memory looked in where the route starts with `tm-exact`, and a
/// payload assembled for each engine by the plan `config` makes for it,
/// every text through `redactor`. What is proposed for it is held to the
/// glossary and the style guide of `material`.
#[must_use]
pub fn prepare(
    subject: &Subject<'_>,
    material: &Material<'_>,
    config: &Config,
    redactor: &Redactor,
) -> Job {
    prepared(subject, material, &Asks::of(material), config, redactor)
}

/// The job [`prepare`] makes, held to `asks`, which many jobs share.
pub(crate) fn prepared(
    subject: &Subject<'_>,
    material: &Material<'_>,
    asks: &Asks,
    config: &Config,
    redactor: &Redactor,
) -> Job {
    let target = subject.target;
    let level = *config.context.levels.get(target);
    let alone = Plan::preset(ContextPreset::Lean, Audience::Llm, ContextLevel::Text);
    let mut base = assemble(subject, &Material::default(), &alone, redactor);
    // A limit on length is a check and not context, so it holds whatever
    // an engine was told.
    base.max_length = subject.max_length;
    let mut steps = Vec::new();
    let mut remembered = None;
    for proposer in config.route.get(target) {
        match proposer {
            Proposer::Memory => remembered = exact(subject, material),
            Proposer::Engine(id) => {
                if let Some(plan) = Plan::for_engine(config, id, target) {
                    let payload = assemble(subject, material, &plan, redactor);
                    steps.push(Step::Engine {
                        id: id.clone(),
                        payload,
                    });
                }
            }
            Proposer::Human => {
                let preset = config.context.limits.preset.unwrap_or_default();
                let plan = Plan::preset(preset, Audience::Llm, level);
                let payload = assemble(subject, material, &plan, redactor);
                steps.push(Step::Human { payload });
            }
        }
    }
    Job {
        steps,
        remembered,
        base,
        asks: asks.clone(),
        library: None,
        redactor: redactor.clone(),
    }
}

/// What the memory has for exactly this source: for this key, or else for
/// every other that has it alike, with nothing to note.
fn exact(subject: &Subject<'_>, material: &Material<'_>) -> Option<Proposal> {
    let entry = subject.entry;
    let best = material.memory?.exact(&entry.message, &entry.key)?;
    let texts = best.text.variants.iter();
    Some(Proposal {
        engine: MEMORY.to_owned(),
        texts: texts
            .map(|variant| Said::new(&written(&variant.when), &variant.text))
            .collect(),
        confidence: Some(100),
        note: None,
    })
}

/// What came of one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// The translation, or why there is none.
    pub outcome: Outcome,
    /// What each engine that had no proposal said, by its id, in order.
    pub errors: Vec<(String, EngineError)>,
}

/// What came of one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It passed the checks, and may be written.
    Translated(Translation),
    /// The last proposal failed the checks, or no engine proposed anything.
    /// It is not written: the problems are its check results.
    Failed {
        /// What the checks found, warnings included.
        problems: Vec<Problem>,
        /// The last proposal, for a person to start from.
        proposal: Option<Proposal>,
    },
    /// A person was asked, with the last proposal to start from.
    Queued(Option<Attempt>),
    /// The run's budget was spent before it could be asked for.
    Stopped,
}

/// Where a message is in its chain.
///
/// A step is taken from `ahead` once, and asked again at most once, out of
/// `spare`. So a chain ends whatever its engines answer, and none is paid
/// for a third attempt.
#[derive(Debug)]
struct Progress<'j> {
    /// The steps it has yet to come to.
    ahead: slice::Iter<'j, Step>,
    /// The step it is at.
    now: Option<&'j Step>,
    /// The step it is at, until that is to be asked again.
    spare: Option<&'j Step>,
    /// The step to ask again before going on.
    again: Option<&'j Step>,
    attempt: Option<Attempt>,
    errors: Vec<(String, EngineError)>,
    outcome: Option<Outcome>,
}

impl<'j> Progress<'j> {
    fn new(job: &'j Job) -> Self {
        Self {
            ahead: job.steps.iter(),
            now: None,
            spare: None,
            again: None,
            attempt: None,
            errors: Vec::new(),
            outcome: None,
        }
    }

    /// The step to take: the one to ask again, or else the next.
    fn step(&mut self) -> Option<&'j Step> {
        self.now = self.again.take().or_else(|| {
            self.spare = self.ahead.next();
            self.spare
        });
        self.now
    }

    fn erred(&mut self, engine: &str, error: EngineError) {
        self.errors.push((engine.to_owned(), error));
    }
}

/// The tokens spent, counted across the runs that share it: a server's
/// requests, which a budget holds together as it holds one run.
#[derive(Debug, Default)]
pub struct Spent(Mutex<u64>);

impl Spent {
    /// The tokens spent so far.
    #[must_use]
    pub fn tokens(&self) -> u64 {
        *self.held()
    }

    fn held(&self) -> std::sync::MutexGuard<'_, u64> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a run counts what it spends in: its own count, or one it shares.
#[derive(Debug)]
enum Counted<'r> {
    Own(Spent),
    Shared(&'r Spent),
}

impl Counted<'_> {
    fn spent(&self) -> &Spent {
        match self {
            Self::Own(spent) => spent,
            Self::Shared(spent) => spent,
        }
    }
}

/// A run: the engines, the people, the cache and the checks, and what has
/// been spent.
#[derive(Debug)]
pub struct Run<'r, E, K> {
    engines: &'r BTreeMap<String, E>,
    human: &'r Human,
    cache: &'r K,
    checks: &'r Checks,
    budget: Option<u64>,
    spent: Counted<'r>,
}

impl<'r, E: Engine, K: Cache> Run<'r, E, K> {
    /// A run of `engines`, by their ids, that asks people through `human`,
    /// keeps answers in `cache`, and holds proposals to the checks and the
    /// budget of `config`.
    #[must_use]
    pub fn new(
        engines: &'r BTreeMap<String, E>,
        human: &'r Human,
        cache: &'r K,
        config: &'r Config,
    ) -> Self {
        Self {
            engines,
            human,
            cache,
            checks: &config.checks,
            budget: config.budget.map(|budget| budget.per_run),
            spent: Counted::Own(Spent::default()),
        }
    }

    /// The same run, counting what it spends in `spent`, which other runs
    /// count in too: the budget holds them together, what they spent before
    /// included.
    #[must_use]
    pub fn counting(self, spent: &'r Spent) -> Self {
        Self {
            spent: Counted::Shared(spent),
            ..self
        }
    }

    /// The tokens spent so far, as the services counted them where they
    /// did, and as they were estimated where not: by every run that counts
    /// where this one does.
    #[must_use]
    pub fn spent(&self) -> u64 {
        self.spent.spent().tokens()
    }

    /// What comes of each job, in their order.
    pub async fn translate(&self, jobs: &[Job]) -> Vec<Done> {
        let mut states: Vec<Progress<'_>> = jobs.iter().map(|job| self.start(job)).collect();
        loop {
            let mut groups: Vec<(&'r String, &'r E, Vec<usize>)> = Vec::new();
            for (index, (job, state)) in jobs.iter().zip(&mut states).enumerate() {
                let Some((id, engine)) = self.next(job, state) else {
                    continue;
                };
                match groups.iter_mut().find(|(group, ..)| *group == id) {
                    Some((.., members)) => members.push(index),
                    None => groups.push((id, engine, vec![index])),
                }
            }
            if groups.is_empty() {
                break;
            }
            for (id, engine, members) in groups {
                let mut at: Vec<(&Job, &mut Progress<'_>)> = jobs
                    .iter()
                    .zip(&mut states)
                    .enumerate()
                    .filter(|(index, _)| members.contains(index))
                    .map(|(_, pair)| pair)
                    .collect();
                self.ask(id, engine, &mut at).await;
            }
        }
        states
            .into_iter()
            .map(|state| Done {
                outcome: state.outcome.unwrap_or(Outcome::Stopped),
                errors: state.errors,
            })
            .collect()
    }

    /// The progress of `job`, which is done where the memory has a
    /// translation that passes.
    fn start<'j>(&self, job: &'j Job) -> Progress<'j> {
        let mut progress = Progress::new(job);
        if let Some(remembered) = &job.remembered {
            let problems = job.problems(&remembered.texts, self.checks);
            if problems.iter().all(|problem| !problem.blocks()) {
                let found = translation(&job.base, remembered.clone(), problems);
                progress.outcome = Some(Outcome::Translated(found));
            }
        }
        progress
    }

    /// The engine `job` is to be asked by next, by its id, or `None` where
    /// it is done, which it is made where its chain has ended.
    fn next(&self, job: &Job, state: &mut Progress<'_>) -> Option<(&'r String, &'r E)> {
        if state.outcome.is_some() {
            return None;
        }
        while let Some(step) = state.step() {
            let (id, payload) = match step {
                Step::Engine { id, payload } => (id, payload),
                Step::Human { payload } => {
                    let ask = Ask {
                        payload,
                        draft: state.attempt.as_ref(),
                    };
                    self.human.record(&ask);
                    state.outcome = Some(Outcome::Queued(state.attempt.take()));
                    return None;
                }
            };
            let engines: &'r BTreeMap<String, E> = self.engines;
            let Some((id, engine)) = engines.get_key_value(id) else {
                let unready = EngineError::Unready("it could not be set up".to_owned());
                state.erred(id, unready);
                continue;
            };
            let passes = state.attempt.as_ref().is_some_and(Attempt::passes);
            if engine.kind() == Kind::Mt && passes {
                continue;
            }
            if payload.redactions.message {
                state.erred(id, EngineError::Withheld);
            } else if payload.fit.over() {
                let over = EngineError::OverBudget {
                    size: payload.fit.size,
                    most: most(payload.fit.request),
                };
                state.erred(id, over);
            } else {
                return Some((id, engine));
            }
        }
        state.outcome = Some(finish(job, state));
        None
    }

    /// Asks `engine`, whose id is `id`, for every job in `at`, from the cache where it
    /// can, and within the budget.
    async fn ask(&self, id: &str, engine: &E, at: &mut [(&Job, &mut Progress<'_>)]) {
        let kind = engine.kind();
        let version = engine.version();
        let mut answers: Vec<Option<Result<Proposal, EngineError>>> = Vec::new();
        // What is asked, by its key, and every job it is asked for: two that
        // would be asked the same are asked once.
        let mut sent: Vec<(String, Vec<usize>)> = Vec::new();
        let mut reserved = 0;
        for (index, (job, state)) in at.iter_mut().enumerate() {
            let ask = asking(job, state, kind);
            let key = cache::key(ask.payload, id, &version, ask.draft);
            if let Some((_, members)) = sent.iter_mut().find(|(asked, _)| *asked == key) {
                members.push(index);
                answers.push(None);
                continue;
            }
            let cached = self.cache.get(&key).await;
            if cached.is_none() {
                let cost = ask.cost();
                if self.afford(cost) {
                    reserved += cost;
                    sent.push((key, vec![index]));
                } else {
                    state.outcome = Some(Outcome::Stopped);
                }
            }
            answers.push(cached.map(Ok));
        }
        let asks: Vec<Ask<'_>> = sent
            .iter()
            .filter_map(|(_, members)| at.get(*members.first()?))
            .map(|(job, state)| asking(job, state, kind))
            .collect();
        let proposed = if asks.is_empty() {
            Proposed::default()
        } else {
            engine.propose(&asks).await
        };
        drop(asks);
        self.settle_budget(reserved, proposed.spent);
        let mut proposed = proposed.answers.into_iter();
        for (key, members) in sent {
            // An engine that leaves one out is passed over for it, as for any
            // other error: asked again, it would be paid again.
            let result = proposed.next().unwrap_or_else(|| {
                Err(EngineError::Malformed(
                    "the engine left this message out".to_owned(),
                ))
            });
            if let Ok(proposal) = &result {
                self.cache.put(&key, proposal).await;
            }
            for index in members {
                if let Some(answer) = answers.get_mut(index) {
                    *answer = Some(result.clone());
                }
            }
        }
        for ((job, state), answer) in at.iter_mut().zip(answers) {
            match answer {
                Some(Ok(proposal)) => self.settle(job, state, kind, proposal),
                Some(Err(error)) => state.erred(id, error),
                None => {}
            }
        }
    }

    /// Whether `cost` more tokens may be spent, which they then are.
    fn afford(&self, cost: u64) -> bool {
        let mut spent = self.spent.spent().held();
        if self.budget.is_some_and(|most| *spent + cost > most) {
            return false;
        }
        *spent += cost;
        true
    }

    /// Counts what was `reserved` as what it came to, `spent`.
    fn settle_budget(&self, reserved: u64, spent: u64) {
        let mut total = self.spent.spent().held();
        *total = total.saturating_sub(reserved).saturating_add(spent);
    }

    /// Holds what an engine of `kind` proposed to the checks. A language
    /// model whose proposal fails them is asked once more.
    fn settle(&self, job: &Job, state: &mut Progress<'_>, kind: Kind, proposal: Proposal) {
        let problems = job.problems(&proposal.texts, self.checks);
        let attempt = Attempt::new(proposal, problems, &job.redactor);
        if kind == Kind::Llm && !attempt.passes() {
            state.again = state.spare.take();
        }
        state.attempt = Some(attempt);
    }
}

/// What an engine of `kind` is asked for `job`: a language model is handed
/// the earlier attempt too.
fn asking<'a>(job: &'a Job, state: &'a Progress<'_>, kind: Kind) -> Ask<'a> {
    Ask {
        payload: state.now.map_or(&job.base, Step::payload),
        draft: state.attempt.as_ref().filter(|_| kind == Kind::Llm),
    }
}

/// What a chain that has ended comes to.
fn finish(job: &Job, state: &mut Progress<'_>) -> Outcome {
    match state.attempt.take().map(Attempt::into_parts) {
        Some((proposal, problems)) if problems.iter().all(|problem| !problem.blocks()) => {
            Outcome::Translated(translation(&job.base, proposal, problems))
        }
        Some((proposal, problems)) => Outcome::Failed {
            problems,
            proposal: Some(proposal),
        },
        None => Outcome::Failed {
            problems: Vec::new(),
            proposal: None,
        },
    }
}

/// The most a request may cost.
fn most(request: PerRequest) -> u32 {
    match request {
        PerRequest::Tokens(most) | PerRequest::Chars(most) => most,
    }
}
