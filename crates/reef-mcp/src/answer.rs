//! What a tool answers: Reef's words, and apart from them the project's data.

use lunarlight_mcp::{Content, Outcome, ToolResult};
use lunarlight_redact::Redactor;
use reef_checks::{Problem, Said};
use reef_model::Entry;
use serde::Serialize;
use serde_json::{Value, json};

/// The most bytes of data in one answer.
const MOST: usize = 64 * 1024;

/// The most characters of one text in an answer. The rest of it is counted.
const LONGEST: usize = 2_000;

/// What Reef says of an answer: words of its own and numbers, and nothing a
/// project holds, so that no text of a project is ever read as Reef's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Words(String);

impl Words {
    pub(crate) fn new(words: &'static str) -> Self {
        Self(words.to_owned())
    }

    /// The same, and `words` after a space.
    pub(crate) fn and(mut self, words: &'static str) -> Self {
        self.0.push(' ');
        self.0.push_str(words);
        self
    }

    /// `count` and what is counted, as `one` or as `many`.
    pub(crate) fn count(count: usize, one: &'static str, many: &'static str) -> Self {
        Self(format!("{count} {}", if count == 1 { one } else { many }))
    }
}

/// What a tool answers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Answer {
    words: Words,
    data: Value,
    failed: bool,
}

/// An answer, or the refusal that is one.
pub(crate) type Answered = Result<Answer, Answer>;

impl Answer {
    /// `words`, and `data` of the project's.
    pub(crate) const fn new(words: Words, data: Value) -> Self {
        Self {
            words,
            data,
            failed: false,
        }
    }

    /// That the tool did not do what it was asked: `why` in a word an
    /// assistant may tell apart, what is wrong and what to do, and what of
    /// the project it is about, an object.
    pub(crate) fn refused(why: &'static str, words: &'static str, mut data: Value) -> Self {
        if let Value::Object(members) = &mut data {
            members.insert("refused".to_owned(), json!(why));
        }
        Self {
            words: Words::new(words),
            data,
            failed: true,
        }
    }

    /// The answer as the protocol writes it, every text through `withheld`.
    pub(crate) fn outcome(self, withheld: &Redactor) -> Outcome {
        Outcome::Tool(self.result(withheld))
    }

    /// The same, as what the tool came to.
    pub(crate) fn result(mut self, withheld: &Redactor) -> ToolResult {
        withhold(&mut self.data, withheld);
        let mut written = self.data.to_string();
        if written.len() > MOST {
            self = Self::refused(
                "too_large",
                "The answer is larger than one may be. Ask for less: name fewer keys or \
                 languages, or a smaller `most`.",
                json!({}),
            );
            written = self.data.to_string();
        }
        let content = vec![Content::text(&self.words.0), Content::text(&written)];
        let result = ToolResult::new(content);
        if self.failed { result.failed() } else { result }
    }
}

/// Every text of `data` through `withheld`.
fn withhold(data: &mut Value, withheld: &Redactor) {
    match data {
        Value::String(text) => *text = withheld.text(text).into_owned(),
        Value::Array(items) => items.iter_mut().for_each(|item| withhold(item, withheld)),
        Value::Object(members) => {
            let members = members.iter_mut();
            members.for_each(|(_, value)| withhold(value, withheld));
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// A text of a message, by its condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Wording {
    /// When it is shown: left out for one that always is.
    #[serde(skip_serializing_if = "String::is_empty")]
    when: String,
    text: String,
    /// How many of its characters are not here, where that is any.
    #[serde(skip_serializing_if = "Option::is_none")]
    left_out: Option<usize>,
}

impl Wording {
    fn of(said: Said) -> Self {
        let (text, left_out) = cut(&said.text);
        Self {
            when: said.when,
            text,
            left_out: (left_out > 0).then_some(left_out),
        }
    }
}

/// The texts of `entry`.
pub(crate) fn texts(entry: &Entry) -> Vec<Wording> {
    reef_checks::said(entry)
        .into_iter()
        .map(Wording::of)
        .collect()
}

/// The start of `text`, and how many characters come after it.
fn cut(text: &str) -> (String, usize) {
    let start = text.chars().take(LONGEST).collect();
    (start, text.chars().skip(LONGEST).count())
}

/// `text` as it is said once, its end cut off with `…` where it is long.
pub(crate) fn short(text: &str) -> String {
    let (mut start, left) = cut(text);
    if left > 0 {
        start.push('…');
    }
    start
}

/// What a check found in a text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Found {
    /// The check, by the code `check` explains it by.
    code: &'static str,
    /// Whether it keeps the text from passing.
    fails: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    when: String,
    what: String,
}

/// `problems`, as an answer holds them.
pub(crate) fn found(problems: &[Problem]) -> Vec<Found> {
    let problems = problems.iter().map(|problem| Found {
        code: problem.check.name(),
        fails: problem.blocks(),
        when: problem.when.clone(),
        what: short(&problem.what),
    });
    problems.collect()
}

/// Files, each with what is said of it.
pub(crate) fn notes<'n>(notes: impl Iterator<Item = (&'n str, &'n str)>) -> Vec<Value> {
    notes
        .take(FILES)
        .map(|(path, what)| json!({ "path": path, "what": short(what) }))
        .collect()
}

/// The most files an answer says something of beside what it was asked.
const FILES: usize = 10;

#[cfg(test)]
mod tests;
