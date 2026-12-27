//! A translation as a person types it, and what a save of it sends.

use crate::api::{Found, Message, Text};

/// One text of a translation being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// When it is shown, as the server writes its condition.
    pub when: String,
    /// What is typed.
    pub text: String,
    /// Whether a translation into the language needs one: not where only the
    /// translation there now has it.
    pub asked: bool,
    /// The text there now, where there is one.
    was: Option<String>,
}

/// A translation being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// The version of the message it is typed against.
    pub seen: String,
    /// Each of its texts: those the language needs first.
    pub fields: Vec<Field>,
}

impl Draft {
    /// The translation of `message` as it is there now.
    #[must_use]
    pub fn of(message: &Message) -> Self {
        let there = message.translation.as_deref().unwrap_or_default();
        let field = |when: &String, asked| {
            let was = there.iter().find(|text| text.when == *when);
            let was = was.map(|text| text.text.clone());
            Field {
                when: when.clone(),
                text: was.clone().unwrap_or_default(),
                asked,
                was,
            }
        };
        let asked = message.asked.iter().map(|when| field(when, true));
        let besides = there.iter().map(|text| &text.when);
        let besides = besides.filter(|when| !message.asked.contains(when));
        Self {
            seen: message.version.clone(),
            fields: asked
                .chain(besides.map(|when| field(when, false)))
                .collect(),
        }
    }

    /// `texts` as they were typed, over `message` as it is there now: none is
    /// lost, also where the message has its condition no more.
    #[must_use]
    pub fn over(message: &Message, texts: &[Text]) -> Self {
        let mut draft = Self::of(message);
        for field in &mut draft.fields {
            let typed = texts.iter().find(|text| text.when == field.when);
            field.text = typed.map(|text| text.text.clone()).unwrap_or_default();
        }
        for text in texts {
            let known = draft.fields.iter().any(|field| field.when == text.when);
            if !known && !text.text.is_empty() {
                draft.fields.push(Field {
                    when: text.when.clone(),
                    text: text.text.clone(),
                    asked: false,
                    was: None,
                });
            }
        }
        draft
    }

    /// `text` typed as the one for `when`.
    pub fn write(&mut self, when: &str, text: String) {
        let mut fields = self.fields.iter_mut();
        if let Some(field) = fields.find(|field| field.when == when) {
            field.text = text;
        }
    }

    /// Every text as it is typed, those left empty too: what is put back is
    /// what there was.
    #[must_use]
    pub fn typed(&self) -> Vec<Text> {
        let fields = self.fields.iter();
        let typed = fields.map(|field| Text {
            when: field.when.clone(),
            text: field.text.clone(),
        });
        typed.collect()
    }

    /// Whether any of `texts` has a field here to be put into.
    #[must_use]
    pub fn takes(&self, texts: &[Text]) -> bool {
        let has = |text: &Text| self.fields.iter().any(|field| field.when == text.when);
        texts.iter().any(has)
    }

    /// Each of `texts` put into the field of its condition. A field none of
    /// them is for stays as it is.
    pub fn put(&mut self, texts: &[Text]) {
        for text in texts {
            self.write(&text.when, text.text.clone());
        }
    }

    /// Whether it says anything else than what is there now.
    #[must_use]
    pub fn changed(&self) -> bool {
        let there = |field: &Field| field.text == field.was.as_deref().unwrap_or_default();
        !self.fields.iter().all(there)
    }

    /// Whether the text for `when` is one nobody came to yet: it is empty,
    /// and there was none.
    #[must_use]
    pub fn waits(&self, when: &str) -> bool {
        let field = self.fields.iter().find(|field| field.when == when);
        field.is_some_and(|field| field.text.is_empty() && field.was.is_none())
    }

    /// Its texts, as they are checked and saved. A text nobody wrote is left
    /// out, so that the checks say it is not there; one the language does not
    /// need is taken out by emptying it.
    #[must_use]
    pub fn texts(&self) -> Vec<Text> {
        let fields = self.fields.iter();
        let written = fields
            .filter(|field| !field.text.is_empty() || (field.asked && field.was.is_some()))
            .map(|field| Text {
                when: field.when.clone(),
                text: field.text.clone(),
            });
        written.collect()
    }
}

/// Those of `problems` that are about the text for `when`.
#[must_use]
pub fn about(problems: &[Found], when: &str) -> Vec<Found> {
    let about = problems.iter().filter(|found| found.when == when);
    about.cloned().collect()
}

/// Those of `problems` that are about no text of `draft`.
#[must_use]
pub fn besides(problems: &[Found], draft: &Draft) -> Vec<Found> {
    let has = |when: &str| draft.fields.iter().any(|field| field.when == when);
    let besides = problems.iter().filter(|found| !has(&found.when));
    besides.cloned().collect()
}

#[cfg(test)]
pub(crate) mod tests;
