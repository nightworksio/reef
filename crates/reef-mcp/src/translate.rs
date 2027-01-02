//! `translate`: the project's engines asked for what is missing, as
//! `reef translate` asks them.

use reef_config::Per;
use reef_context::Code;
use reef_engines::project::{
    self, Answers, Asked, Came, Plan, Project, Reported, Translated, apply,
};
use reef_engines::{Human, Run};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Reef;
use crate::answer::{Answer, Answered, Words, found, notes, short};
use crate::reef::{keys, unknown, unread};

/// The most messages an answer names, those that are not written first.
const NAMED: usize = 50;

/// What `translate` is asked.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Translate {
    keys: Vec<String>,
    #[serde(default)]
    pub(crate) locales: Vec<String>,
}

/// That the budget is spent, which is counted over `per`.
fn spent(per: Per) -> Answer {
    let said = match per {
        Per::Run => {
            "Nothing was asked: the engines were asked for as much as the project's budget lets one \
             run of `reef mcp` ask. A person may raise it in `[context.budget]`, or translate the \
             rest."
        }
        Per::Day => {
            "Nothing was asked: today's budget for the project's engines is spent. Ask again \
             tomorrow. A person may raise it in `[context.budget]`, or translate the rest."
        }
        Per::Month => {
            "Nothing was asked: this month's budget for the project's engines is spent. A person \
             may raise it in `[context.budget]`, or translate the rest."
        }
    };
    Answer::refused("spent", said, json!({}))
}

/// That nobody knows what is left of it.
fn uncounted() -> Answer {
    Answer::refused(
        "uncounted",
        "Nothing was asked: the store did not say what is left of the project's budget. Ask again.",
        json!({}),
    )
}

impl Reef {
    pub(crate) async fn translate(&self, asked: Translate) -> Answered {
        let keys = keys(asked.keys);
        // Without a key it would ask for every one there is.
        if keys.is_empty() {
            return Err(Answer::refused(
                "no_keys",
                "Name the keys to translate.",
                json!({}),
            ));
        }
        let mut asked = Asked {
            locales: self.languages(&asked.locales)?,
            keys,
            ..Asked::default()
        };
        // One call asks at a time: what the first is paid for, the second
        // finds translated or kept.
        let _asking = self.engines.asking.lock().await;
        if let Some(budget) = self.config.budget {
            let reached = self.engines.spent.reached(budget.tokens).await;
            if reached.map_err(|_| uncounted())? {
                return Err(spent(budget.per));
            }
        }
        let reading = self.reading(Some(&asked.locales)).await?;
        asked.except.clone_from(&reading.apart);
        let sources = self.read(&reading, None).await?;
        let unknown = json!(unknown(&sources, &asked.keys));
        let code = if asked.wants_code(&self.config) {
            Some(self.context(&reading.paths).await)
        } else {
            None
        };
        let project = Project {
            code: code.as_ref().map(|code| code as &(dyn Code + Sync)),
            ..self.project(&reading)
        };
        let (instead, redactor) = (&reading.instead, &self.engines.redactor);
        let plan = project::plan_over(&project, instead, &asked, redactor, &self.clock).await;
        let plan = plan.map_err(|why| unread(&why))?;
        let passed = reading.unshown.iter().chain(&reading.waiting);
        let passed = passed.map(|note| (note.path.as_str(), note.what.as_str()));
        let noted = plan.notes().iter();
        let noted = noted.map(|note| (note.path.as_str(), note.what.as_str()));
        let passed = notes(passed.chain(noted));
        let translated = self.asked(plan).await?;
        let _writing = self.writing.lock().await;
        self.write(&reading, translated.files).await?;
        Ok(reported(&translated.messages, &unknown, &passed))
    }

    /// What the engines make of `plan`, their answers kept in the project's
    /// cache whatever comes of them, since they were paid for.
    async fn asked(&self, plan: Plan) -> Result<Translated, Answer> {
        let answers = Answers::read(&self.files).await.map_err(|why| {
            Answer::refused(
                "unread",
                "The engines' earlier answers do not read. Put their file right, or remove it.",
                json!({ "path": project::CACHE, "what": short(&why) }),
            )
        })?;
        let (human, engines) = (Human::default(), &self.engines);
        let run = Run::new(&engines.built, &human, answers.cache(), &self.config);
        let done = run.counting(&engines.spent).translate(plan.jobs()).await;
        let kept: Vec<_> = answers.added().into_iter().collect();
        // A cache that cannot be written costs money the next time, and no
        // translation now.
        apply(&self.files, &kept).await;
        Ok(plan.finish(&self.config, done, &self.clock))
    }
}

/// What came of each of `messages`.
fn reported(messages: &[Reported], unknown: &Value, passed: &[Value]) -> Answer {
    let (written, rest): (Vec<_>, Vec<_>) = messages
        .iter()
        .partition(|message| matches!(message.came, Came::Written { .. }));
    let (made, left) = (written.len(), rest.len());
    let named = rest.into_iter().chain(written).take(NAMED).map(came);
    let mut words = Words::count(
        made,
        "translation was written, for a person to review.",
        "translations were written, for a person to review.",
    );
    if messages.is_empty() {
        words = words.and("Nothing was missing: what is translated is left as it is.");
    }
    if left > 0 {
        words =
            words.and("Not every message was: `messages` says why, and is a person's to look at.");
    }
    if messages.len() > NAMED {
        words = words.and("Not every message is named here.");
    }
    let data = json!({
        "written": made,
        "left": left,
        "messages": named.collect::<Vec<_>>(),
        "unknown_keys": unknown,
        "passed_over": passed,
    });
    Answer::new(words, data)
}

/// What came of one message.
fn came(reported: &Reported) -> Value {
    let (came, what, problems) = match &reported.came {
        Came::Written {
            state, warnings, ..
        } => ("written", Some(state.to_string()), found(warnings)),
        Came::Failed(problems) => ("failed", None, found(problems)),
        Came::Queued => ("for_a_person", None, Vec::new()),
        Came::Stopped => ("budget_spent", None, Vec::new()),
        Came::Refused(why) => ("refused", Some(short(why)), Vec::new()),
    };
    let silent = reported.errors.iter().map(|(engine, error)| {
        // What its service said is for whoever runs it.
        json!({ "engine": engine, "why": error.plainly() })
    });
    json!({
        "key": short(reported.key.as_str()),
        "locale": reported.locale.to_string(),
        "path": reported.path,
        "came": came,
        "what": what,
        "found": problems,
        "silent": silent.collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests;
